//! Keeps the key of this computer in the Credential Manager and the paired phones in a file.

use std::{io, path::PathBuf};

use ledge_core::store::{load_json, save_json};
use ledge_phone::{DeviceId, Identity, PairedDevice, Store};
use ledge_win::credentials::{self, Credential, CredentialName};
use serde::{Deserialize, Serialize};

const IDENTITY: &str = "phone/identity";

pub struct PhoneStore {
    /// Holds names and public certificates only.
    pub paired: PathBuf,
}

/// The bytes in hexadecimal: lists of numbers would not fit in a credential.
#[derive(Serialize, Deserialize)]
struct StoredIdentity {
    device_id: DeviceId,
    certificate: String,
    private_key: String,
}

impl Store for PhoneStore {
    fn load_identity(&self) -> io::Result<Option<Identity>> {
        let stored = credentials::read(&name()).map_err(io::Error::other)?;
        stored
            .map(|credential| read_identity(&credential.secret))
            .transpose()
    }

    fn save_identity(&self, identity: &Identity) -> io::Result<()> {
        let credential = Credential {
            user: identity.device_id.as_str().to_owned(),
            secret: write_identity(identity)?,
        };
        credentials::write(&name(), &credential).map_err(io::Error::other)
    }

    fn load_paired(&self) -> io::Result<Vec<PairedDevice>> {
        let paired = load_json(&self.paired).map_err(io::Error::other)?;
        Ok(paired.unwrap_or_default())
    }

    fn save_paired(&self, devices: &[PairedDevice]) -> io::Result<()> {
        save_json(&self.paired, &devices).map_err(io::Error::other)
    }
}

fn name() -> CredentialName {
    CredentialName(IDENTITY.to_owned())
}

fn write_identity(identity: &Identity) -> io::Result<String> {
    Ok(serde_json::to_string(&StoredIdentity {
        device_id: identity.device_id.clone(),
        certificate: to_hexadecimal(&identity.certificate),
        private_key: to_hexadecimal(&identity.private_key),
    })?)
}

fn read_identity(text: &str) -> io::Result<Identity> {
    let stored: StoredIdentity = serde_json::from_str(text)?;
    let bytes = |digits: &str| from_hexadecimal(digits).ok_or(io::ErrorKind::InvalidData);
    Ok(Identity {
        certificate: bytes(&stored.certificate)?,
        private_key: bytes(&stored.private_key)?,
        device_id: stored.device_id,
    })
}

fn to_hexadecimal(bytes: &[u8]) -> String {
    let digit = |value: u8| char::from_digit(value.into(), 16).unwrap_or_default();
    bytes
        .iter()
        .flat_map(|byte| [digit(byte >> 4), digit(byte & 0xf)])
        .collect()
}

fn from_hexadecimal(text: &str) -> Option<Vec<u8>> {
    let (pairs, []) = text.as_bytes().as_chunks::<2>() else {
        return None;
    };
    pairs
        .iter()
        .map(|pair| u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;

    /// What the Credential Manager accepts for one secret.
    const MAX_SECRET_BYTES: usize = 2560;

    #[test]
    fn an_identity_comes_back_and_fits_in_a_credential() -> Result<(), Box<dyn std::error::Error>> {
        let identity = Identity::generate(SystemTime::now())?;
        let text = write_identity(&identity)?;
        assert!(text.len() < MAX_SECRET_BYTES);
        let read = read_identity(&text)?;
        assert_eq!(read.device_id, identity.device_id);
        assert_eq!(read.certificate, identity.certificate);
        assert_eq!(read.private_key, identity.private_key);
        Ok(())
    }

    #[test]
    fn damaged_text_is_refused() {
        assert_eq!(from_hexadecimal("0aff"), Some(vec![10, 255]));
        assert_eq!(from_hexadecimal("0af"), None);
        assert_eq!(from_hexadecimal("zz"), None);
        assert!(read_identity("{}").is_err());
    }
}
