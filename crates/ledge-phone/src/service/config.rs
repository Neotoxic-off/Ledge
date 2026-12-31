//! Everything the application chooses or injects.

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::identity::store::Store;

const DISCOVERY_PORT: u16 = 1716;
const PACKET_PORTS: RangeInclusive<u16> = 1716..=1764;
const PAYLOAD_PORTS: RangeInclusive<u16> = 1739..=1764;

/// Tells how many bytes the received files may still take.
pub trait FreeSpace: Send + Sync {
    /// # Errors
    /// The free space is unknown, so the file is refused.
    fn available_bytes(&self) -> io::Result<u64>;
}

#[derive(Clone)]
pub struct Config {
    /// Shown by the phones.
    pub device_name: String,
    /// Where received files go. The folder must exist, on a volume with alternate data streams (NTFS).
    pub download_folder: PathBuf,
    pub free_space: Arc<dyn FreeSpace>,
    pub store: Arc<dyn Store>,
    pub network: Network,
    pub timing: Timing,
}

/// The addresses and ports of KDE Connect, unless a test needs others.
#[derive(Clone, Debug)]
pub struct Network {
    pub bind: Ipv4Addr,
    pub discovery_port: u16,
    /// The first free one is used.
    pub packet_ports: RangeInclusive<u16>,
    /// The first free one is used for each sent file.
    pub payload_ports: RangeInclusive<u16>,
    /// Ports a phone may announce.
    pub peer_ports: RangeInclusive<u16>,
    /// Who hears that this computer is here. Windows sends the general broadcast on one network card only, so add
    /// the broadcast address of the others.
    pub announce_to: Vec<SocketAddr>,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            bind: Ipv4Addr::UNSPECIFIED,
            discovery_port: DISCOVERY_PORT,
            packet_ports: PACKET_PORTS,
            payload_ports: PAYLOAD_PORTS,
            peer_ports: PACKET_PORTS,
            announce_to: vec![(Ipv4Addr::BROADCAST, DISCOVERY_PORT).into()],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// For each step of a connection: TCP, TLS, identities, and each later write.
    pub handshake: Duration,
    /// Silence after which a link is probed.
    pub idle: Duration,
    /// Time to answer a pairing request. Phones give up after 25 to 30 seconds.
    pub pairing: Duration,
    /// Silence that ends a file transfer.
    pub payload: Duration,
    /// Shortest time between two connections or announcements of the same address.
    pub connection_gap: Duration,
    /// Time before calling a paired phone that went away.
    pub reconnect: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            handshake: Duration::from_secs(5),
            idle: Duration::from_secs(30),
            pairing: Duration::from_secs(25),
            payload: Duration::from_secs(10),
            connection_gap: Duration::from_millis(500),
            reconnect: Duration::from_secs(2),
        }
    }
}
