//! What the application keeps between two runs.

use std::io;

use serde::{Deserialize, Serialize};

use super::Identity;
use super::device_id::DeviceId;

/// A phone the user accepted. Only this exact certificate can use its id.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PairedDevice {
    pub id: DeviceId,
    pub name: String,
    /// X.509 certificate, DER.
    pub certificate: Vec<u8>,
}

/// Keeps the identity and the paired phones.
pub trait Store: Send + Sync {
    /// Returns `None` only when no identity was ever saved, because a new one loses every pairing.
    ///
    /// # Errors
    /// The storage cannot be read.
    fn load_identity(&self) -> io::Result<Option<Identity>>;

    /// # Errors
    /// The storage cannot be written.
    fn save_identity(&self, identity: &Identity) -> io::Result<()>;

    /// # Errors
    /// The storage cannot be read.
    fn load_paired(&self) -> io::Result<Vec<PairedDevice>>;

    /// Replaces the whole list.
    ///
    /// # Errors
    /// The storage cannot be written.
    fn save_paired(&self, devices: &[PairedDevice]) -> io::Result<()>;
}
