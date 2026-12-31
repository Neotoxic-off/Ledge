//! The service under test, with everything it needs injected.

use std::fs;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ledge_phone::{
    Command, Config, DeviceId, Event, EventKind, FreeSpace, Identity, Network, PairedDevice,
    PhoneRequest, Service, Store, Timing,
};

use super::TestResult;

const EVENT_LIMIT: Duration = Duration::from_secs(5);
pub const FREE_BYTES: u64 = 1_000_000;
pub const NO_FILES: [&str; 0] = [];

#[derive(Default)]
pub struct MemoryStore {
    pub identity: Mutex<Option<Identity>>,
    pub paired: Mutex<Vec<PairedDevice>>,
    pub is_broken: std::sync::atomic::AtomicBool,
}

impl MemoryStore {
    pub fn paired_count(&self) -> usize {
        self.paired
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

impl Store for MemoryStore {
    fn load_identity(&self) -> io::Result<Option<Identity>> {
        Ok(self
            .identity
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }

    fn save_identity(&self, identity: &Identity) -> io::Result<()> {
        *self.identity.lock().unwrap_or_else(PoisonError::into_inner) = Some(identity.clone());
        Ok(())
    }

    fn load_paired(&self) -> io::Result<Vec<PairedDevice>> {
        Ok(self
            .paired
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }

    fn save_paired(&self, devices: &[PairedDevice]) -> io::Result<()> {
        if self.is_broken.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        *self.paired.lock().unwrap_or_else(PoisonError::into_inner) = devices.to_vec();
        Ok(())
    }
}

struct FixedSpace;

impl FreeSpace for FixedSpace {
    fn available_bytes(&self) -> io::Result<u64> {
        Ok(FREE_BYTES)
    }
}

pub struct Desk {
    pub service: Service,
    pub events: Receiver<Event>,
    pub store: Arc<MemoryStore>,
    pub folder: PathBuf,
    /// Hears the announcements of the service.
    pub announcements: UdpSocket,
}

fn new_folder() -> io::Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{}-{number}", std::process::id()));
    fs::create_dir_all(&folder)?;
    Ok(folder)
}

pub fn short_timing() -> Timing {
    Timing {
        handshake: Duration::from_secs(2),
        idle: Duration::from_secs(20),
        pairing: Duration::from_secs(10),
        payload: Duration::from_secs(2),
        connection_gap: Duration::ZERO,
        reconnect: Duration::from_millis(50),
    }
}

impl Desk {
    pub fn start() -> TestResult<Self> {
        Self::start_with(Arc::default(), short_timing())
    }

    pub fn start_with(store: Arc<MemoryStore>, timing: Timing) -> TestResult<Self> {
        let announcements = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        announcements.set_read_timeout(Some(EVENT_LIMIT))?;
        let folder = new_folder()?;
        let config = Config {
            device_name: "Test desk".into(),
            download_folder: folder.clone(),
            free_space: Arc::new(FixedSpace),
            store: store.clone(),
            network: Network {
                bind: Ipv4Addr::LOCALHOST,
                discovery_port: 0,
                packet_ports: 0..=0,
                payload_ports: 0..=0,
                peer_ports: 1..=u16::MAX,
                announce_to: vec![announcements.local_addr()?],
            },
            timing,
        };
        let (service, events) = Service::start(config)?;
        Ok(Self {
            service,
            events,
            store,
            folder,
            announcements,
        })
    }

    pub fn packet_address(&self) -> SocketAddr {
        (Ipv4Addr::LOCALHOST, self.service.packet_port()).into()
    }

    pub fn discovery_address(&self) -> TestResult<SocketAddr> {
        Ok((Ipv4Addr::LOCALHOST, self.service.discovery_port()?).into())
    }

    /// Progress depends on the speed of the computer, so it is left out.
    pub fn next_event(&self) -> TestResult<EventKind> {
        loop {
            let kind = self.events.recv_timeout(EVENT_LIMIT)?.kind;
            if !matches!(kind, EventKind::FileProgress { .. }) {
                return Ok(kind);
            }
        }
    }

    /// Only for an effect that would already be visible.
    pub fn assert_no_event(&self) {
        let event = self.events.try_recv().ok();
        assert_eq!(event, None);
    }

    pub fn request(&self, device: &DeviceId, request: PhoneRequest) {
        self.service.send(device.clone(), Command::Request(request));
    }

    pub fn file_names(&self) -> io::Result<Vec<String>> {
        let entries = fs::read_dir(&self.folder)?;
        let names = entries.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()));
        let mut sorted = names.collect::<io::Result<Vec<_>>>()?;
        sorted.sort();
        Ok(sorted)
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        // A leftover folder is removed with the target folder.
        fs::remove_dir_all(&self.folder).ok();
    }
}
