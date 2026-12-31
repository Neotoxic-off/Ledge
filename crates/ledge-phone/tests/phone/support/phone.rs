//! A phone that follows the protocol, unless a test makes it lie.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ledge_phone::{Command, DeviceId, EventKind, Identity, PairingCommand, Trust};
use rustls::SupportedProtocolVersion;
use rustls::version::TLS12;
use serde_json::{Value, json};

use super::TestResult;
use super::desk::Desk;
use super::tls::{Credentials, Duplex, accept_as_server, connect_as_client};

const SOCKET_LIMIT: Duration = Duration::from_secs(5);
pub const PHONE_NAME: &str = "Test phone";

/// What an identity packet says.
#[derive(Clone, Debug)]
pub struct Claim {
    pub id: String,
    pub version: i64,
}

#[derive(Clone)]
pub struct Phone {
    pub id: DeviceId,
    /// Sent before TLS.
    pub plain: Claim,
    /// Sent over TLS.
    pub secure: Claim,
    pub credentials: Credentials,
    pub tls_version: &'static SupportedProtocolVersion,
}

impl From<Identity> for Phone {
    fn from(identity: Identity) -> Self {
        let claim = Claim {
            id: identity.device_id.as_str().to_owned(),
            version: 8,
        };
        Self {
            id: identity.device_id,
            plain: claim.clone(),
            secure: claim,
            credentials: Credentials {
                certificate: identity.certificate,
                private_key: identity.private_key,
            },
            // Android asks for this one.
            tls_version: &TLS12,
        }
    }
}

pub fn packet(kind: &str, body: &Value) -> Value {
    json!({ "id": 0, "type": kind, "body": body })
}

pub fn now_in_seconds() -> TestResult<i64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_secs()
        .try_into()?)
}

impl Phone {
    pub fn new() -> TestResult<Self> {
        Ok(Identity::generate(SystemTime::now())?.into())
    }

    /// Connects after hearing the service.
    pub fn connect(&self, desk: &Desk) -> TestResult<PhoneLink> {
        let mut tcp = TcpStream::connect(desk.packet_address())?;
        tcp.set_read_timeout(Some(SOCKET_LIMIT))?;
        let body = json!({
            "deviceId": self.plain.id, "protocolVersion": self.plain.version,
            "targetDeviceId": desk.service.device_id(), "targetProtocolVersion": "8",
        });
        writeln!(tcp, "{}", packet("kdeconnect.identity", &body))?;
        self.greet(accept_as_server(tcp, &self.credentials, self.tls_version)?)
    }

    /// Announces itself and waits for the service to connect.
    pub fn announce(&self, desk: &Desk) -> TestResult<PhoneLink> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let body = json!({
            "deviceId": self.plain.id, "protocolVersion": self.plain.version,
            "tcpPort": listener.local_addr()?.port(),
        });
        let datagram = packet("kdeconnect.identity", &body).to_string();
        UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?
            .send_to(datagram.as_bytes(), desk.discovery_address()?)?;
        let (tcp, _) = listener.accept()?;
        tcp.set_read_timeout(Some(SOCKET_LIMIT))?;
        let mut request = String::new();
        // One byte at a time: what follows belongs to TLS.
        BufReader::with_capacity(1, tcp.try_clone()?).read_line(&mut request)?;
        let target = serde_json::from_str::<Value>(&request)?;
        assert_eq!(target["body"]["targetDeviceId"], self.plain.id.as_str());
        self.greet(connect_as_client(tcp, &self.credentials, self.tls_version)?)
    }

    fn greet(&self, stream: Box<dyn Duplex>) -> TestResult<PhoneLink> {
        let mut link = PhoneLink {
            stream: BufReader::new(stream),
            id: self.id.clone(),
        };
        let body = json!({
            "deviceId": self.secure.id, "deviceName": PHONE_NAME, "deviceType": "phone",
            "protocolVersion": self.secure.version, "incomingCapabilities": [], "outgoingCapabilities": [],
        });
        link.send("kdeconnect.identity", &body)?;
        let identity = link.receive()?;
        assert_eq!(identity["body"]["protocolVersion"], 8);
        assert_eq!(identity["body"]["deviceName"], "Test desk");
        Ok(link)
    }

    /// Connects and pairs.
    pub fn pair(&self, desk: &Desk) -> TestResult<PhoneLink> {
        let mut link = self.connect(desk)?;
        assert_eq!(desk.next_event()?, connected(Trust::Unpaired));
        link.pair(desk)?;
        Ok(link)
    }

    /// Whether the service hung up without reporting the phone.
    pub fn is_refused(&self, desk: &Desk) -> bool {
        let is_closed = self
            .connect(desk)
            .map_or(true, |mut link| link.receive().is_err());
        is_closed && desk.events.try_recv().is_err()
    }

    /// Offers `content` to the next connection and returns its port.
    pub fn serve(&self, content: Vec<u8>) -> TestResult<u16> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let phone = self.clone();
        // The service may hang up early on purpose, so the outcome is checked on its side.
        thread::spawn(move || phone.serve_once(&listener, &content).is_ok());
        Ok(port)
    }

    fn serve_once(&self, listener: &TcpListener, content: &[u8]) -> TestResult {
        let (tcp, _) = listener.accept()?;
        tcp.set_read_timeout(Some(SOCKET_LIMIT))?;
        let closing = tcp.try_clone()?;
        let mut stream = accept_as_server(tcp, &self.credentials, self.tls_version)?;
        stream.write_all(content)?;
        stream.flush()?;
        Ok(closing.shutdown(std::net::Shutdown::Write)?)
    }

    /// Fetches what the service offers in a packet.
    pub fn fetch(&self, offer: &Value) -> TestResult<Vec<u8>> {
        let port = u16::try_from(
            offer["payloadTransferInfo"]["port"]
                .as_u64()
                .unwrap_or_default(),
        )?;
        let tcp = TcpStream::connect(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))?;
        tcp.set_read_timeout(Some(SOCKET_LIMIT))?;
        let mut content = Vec::new();
        connect_as_client(tcp, &self.credentials, self.tls_version)?.read_to_end(&mut content)?;
        Ok(content)
    }
}

pub fn connected(trust: Trust) -> EventKind {
    EventKind::Connected {
        name: PHONE_NAME.into(),
        trust,
    }
}

pub struct PhoneLink {
    stream: BufReader<Box<dyn Duplex>>,
    pub id: DeviceId,
}

impl PhoneLink {
    pub fn send(&mut self, kind: &str, body: &Value) -> io::Result<()> {
        self.send_line(packet(kind, body).to_string().as_bytes())
    }

    pub fn send_line(&mut self, line: &[u8]) -> io::Result<()> {
        self.stream.get_mut().write_all(&[line, b"\n"].concat())?;
        self.stream.get_mut().flush()
    }

    /// Announces `size` bytes on `port`.
    pub fn offer(&mut self, kind: &str, body: &Value, size: i64, port: u16) -> io::Result<()> {
        let mut offer = packet(kind, body);
        offer["payloadSize"] = size.into();
        offer["payloadTransferInfo"] = json!({ "port": port });
        self.send_line(offer.to_string().as_bytes())
    }

    pub fn receive_line(&mut self) -> io::Result<String> {
        let mut line = String::new();
        match self.stream.read_line(&mut line)? {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            _ => Ok(line),
        }
    }

    pub fn receive(&mut self) -> TestResult<Value> {
        Ok(serde_json::from_str(&self.receive_line()?)?)
    }

    /// Asks to pair and lets the user accept.
    pub fn pair(&mut self, desk: &Desk) -> TestResult {
        self.send(
            "kdeconnect.pair",
            &json!({ "pair": true, "timestamp": now_in_seconds()? }),
        )?;
        let EventKind::PairingRequested(key) = desk.next_event()? else {
            return Err("no pairing request".into());
        };
        desk.service.send(
            self.id.clone(),
            Command::Pairing(PairingCommand::Accept(key)),
        );
        assert_eq!(self.receive()?["body"], json!({ "pair": true }));
        assert_eq!(desk.next_event()?, EventKind::Paired);
        self.expect_resync()
    }

    /// The service asks for the current notifications whenever a paired phone comes.
    pub fn expect_resync(&mut self) -> TestResult {
        assert_eq!(self.receive()?["type"], "kdeconnect.notification.request");
        Ok(())
    }
}
