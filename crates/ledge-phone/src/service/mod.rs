//! The running KDE Connect peer.

pub(crate) mod config;
mod control;
mod discovery;
mod download;
mod handshake;
mod limits;
mod link;
mod pairing;
mod progress;
mod runtime;
mod state;
mod upload;

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use crate::command::Command;
use crate::event::{Event, EventKind};
use crate::greeting::{OwnGreeting, display_name};
use crate::identity::device_id::DeviceId;
use crate::identity::store::Store;
use crate::identity::{Identity, IdentityError};
use config::Config;
use control::ControlMessage;
use limits::Slots;
use runtime::Runtime;
use state::State;
use upload::UploadMessage;

/// Connections that phones opened and that are not verified yet.
const MAX_INCOMING_HANDSHAKES: usize = 42;
/// Announcements can be forged, so they get fewer threads than real connections.
const MAX_OUTGOING_HANDSHAKES: usize = 8;
const MAX_DOWNLOADS: usize = 32;
const WAKE_TIMEOUT: Duration = Duration::from_secs(1);

/// Why the service did not start.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("the identity or the paired phones could not be read or written: {0}")]
    Store(#[source] io::Error),
    #[error(transparent)]
    Identity(#[from] IdentityError),
    #[error("a port of KDE Connect is not available, maybe because another KDE Connect runs: {0}")]
    Port(#[source] io::Error),
    #[error("a thread could not start: {0}")]
    Thread(#[source] io::Error),
}

/// Talks with the phones until it is dropped, which closes every port, connection and thread. Dropping it takes a
/// few seconds when a connection is just being opened.
pub struct Service {
    shared: Arc<Shared>,
}

/// What the threads of the service have in common.
struct Shared {
    config: Config,
    own: Identity,
    own_name: String,
    packet_port: u16,
    discovery: UdpSocket,
    state: Mutex<State>,
    runtime: Runtime,
    outgoing_handshakes: Slots,
    downloads: Slots,
    events: Sender<Event>,
    control: Sender<ControlMessage>,
    uploads: Sender<UploadMessage>,
}

impl Service {
    /// Opens the ports, starts the threads and announces this computer.
    ///
    /// # Errors
    /// See [`StartError`].
    pub fn start(config: Config) -> Result<(Self, Receiver<Event>), StartError> {
        let own = load_identity(config.store.as_ref())?;
        let paired = config.store.load_paired().map_err(StartError::Store)?;
        let (discovery, listener) = open_ports(&config).map_err(StartError::Port)?;
        let packet_port = listener.local_addr().map_err(StartError::Port)?.port();
        let (events, received_events) = channel();
        let (control, control_messages) = channel();
        let (uploads, upload_messages) = channel();
        let shared = Arc::new(Shared {
            own_name: display_name(&config.device_name),
            config,
            own,
            packet_port,
            discovery,
            state: Mutex::new(State::new(paired)),
            runtime: Runtime::default(),
            outgoing_handshakes: Slots::new(MAX_OUTGOING_HANDSHAKES),
            downloads: Slots::new(MAX_DOWNLOADS),
            events,
            control,
            uploads,
        });
        // From here on, an early return drops the service, which stops the threads already started.
        let service = Self { shared };
        service
            .spawn_threads(listener, control_messages, upload_messages)
            .map_err(StartError::Thread)?;
        service.announce();
        Ok((service, received_events))
    }

    fn spawn_threads(
        &self,
        listener: TcpListener,
        control_messages: Receiver<ControlMessage>,
        upload_messages: Receiver<UploadMessage>,
    ) -> io::Result<()> {
        let runtime = &self.shared.runtime;
        let [listening, discovering, controlling, uploading] =
            [(); 4].map(|()| Arc::clone(&self.shared));
        runtime.spawn("listen", move || listening.accept_connections(&listener))?;
        runtime.spawn("discover", move || discovering.hear_announcements())?;
        runtime.spawn("control", move || {
            controlling.run_control(&control_messages);
        })?;
        runtime.spawn("upload", move || {
            uploading.run_uploads(&upload_messages);
        })
    }

    /// Never blocks. A failure comes back as an event.
    pub fn send(&self, device: DeviceId, command: Command) {
        self.shared
            .tell_control(ControlMessage::Command { device, command });
    }

    /// Tells the network that this computer is here, for example after the network changed. Never blocks.
    pub fn announce(&self) {
        self.shared.tell_control(ControlMessage::Announce);
    }

    #[must_use]
    pub fn device_id(&self) -> &DeviceId {
        &self.shared.own.device_id
    }

    /// The TCP port phones connect to.
    #[must_use]
    pub fn packet_port(&self) -> u16 {
        self.shared.packet_port
    }

    /// The UDP port that hears the announcements of phones.
    ///
    /// # Errors
    /// The system does not know the socket any more.
    pub fn discovery_port(&self) -> io::Result<u16> {
        self.shared
            .discovery
            .local_addr()
            .map(|address| address.port())
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.shared.runtime.stop();
        self.shared.tell_control(ControlMessage::Stop);
        self.shared.tell_uploads(UploadMessage::Stop);
        self.shared.wake_listeners();
        self.shared.runtime.join();
    }
}

impl Shared {
    fn emit(&self, device: &DeviceId, kind: EventKind) {
        // The application may stop listening before it drops the service.
        self.events
            .send(Event {
                device: device.clone(),
                kind,
            })
            .ok();
    }

    fn tell_control(&self, message: ControlMessage) {
        // The thread ends only when the service stops.
        self.control.send(message).ok();
    }

    fn tell_uploads(&self, message: UploadMessage) {
        // The thread ends only when the service stops.
        self.uploads.send(message).ok();
    }

    fn greeting(&self) -> OwnGreeting<'_> {
        OwnGreeting {
            id: &self.own.device_id,
            name: &self.own_name,
        }
    }

    /// Threads blocked on the two listening sockets notice the stop when something arrives. When a send fails here,
    /// the queue of the socket is full, so its thread is awake already.
    fn wake_listeners(&self) {
        let bind = self.config.network.bind;
        let own_address = IpAddr::from(if bind.is_unspecified() {
            Ipv4Addr::LOCALHOST
        } else {
            bind
        });
        TcpStream::connect_timeout(
            &SocketAddr::new(own_address, self.packet_port),
            WAKE_TIMEOUT,
        )
        .ok();
        if let Ok(discovery) = self.discovery.local_addr() {
            self.discovery
                .send_to(&[], (own_address, discovery.port()))
                .ok();
        }
    }
}

fn load_identity(store: &dyn Store) -> Result<Identity, StartError> {
    if let Some(identity) = store.load_identity().map_err(StartError::Store)? {
        identity.check()?;
        return Ok(identity);
    }
    let identity = Identity::generate(SystemTime::now())?;
    store.save_identity(&identity).map_err(StartError::Store)?;
    Ok(identity)
}

fn open_ports(config: &Config) -> io::Result<(UdpSocket, TcpListener)> {
    let network = &config.network;
    let discovery = UdpSocket::bind((network.bind, network.discovery_port))?;
    discovery.set_broadcast(true)?;
    Ok((
        discovery,
        bind_first_free(network.bind, network.packet_ports.clone())?,
    ))
}

fn bind_first_free(
    bind: Ipv4Addr,
    ports: std::ops::RangeInclusive<u16>,
) -> io::Result<TcpListener> {
    let mut last_error = io::Error::from(io::ErrorKind::AddrNotAvailable);
    for port in ports {
        match TcpListener::bind((bind, port)) {
            Ok(listener) => return Ok(listener),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}
