//! Who this computer is for the phones.

pub(crate) mod certificate;
pub(crate) mod device_id;
pub(crate) mod store;

use std::fmt;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use device_id::DeviceId;

const HOURS_PER_YEAR: u64 = 365 * 24;
/// Tolerates a phone whose clock is late.
const VALID_SINCE: Duration = Duration::from_hours(HOURS_PER_YEAR);
const VALID_FOR: Duration = Duration::from_hours(10 * HOURS_PER_YEAR);

/// The device id, certificate and private key of this computer. The key is a secret.
#[derive(Clone, Deserialize, Serialize)]
pub struct Identity {
    pub device_id: DeviceId,
    /// Self-signed X.509 certificate, DER.
    pub certificate: Vec<u8>,
    /// PKCS #8, DER.
    pub private_key: Vec<u8>,
}

impl fmt::Debug for Identity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Identity")
            .field("device_id", &self.device_id)
            .finish_non_exhaustive()
    }
}

/// Why the identity of this computer cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("the system random generator failed")]
    Random,
    #[error("the certificate could not be created: {0}")]
    Certificate(#[from] rcgen::Error),
    #[error("the stored certificate does not belong to the stored device id")]
    Mismatch,
}

impl Identity {
    /// Creates a new identity, unknown to every phone.
    ///
    /// # Errors
    /// The random generator or the certificate creation failed.
    pub fn generate(now: SystemTime) -> Result<Self, IdentityError> {
        let device_id = DeviceId::random()?;
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
        let mut parameters = rcgen::CertificateParams::default();
        parameters.not_before = (now - VALID_SINCE).into();
        parameters.not_after = (now + VALID_FOR).into();
        parameters.distinguished_name = rcgen::DistinguishedName::new();
        let name = &mut parameters.distinguished_name;
        name.push(rcgen::DnType::CommonName, device_id.as_str());
        name.push(rcgen::DnType::OrganizationName, "KDE");
        name.push(rcgen::DnType::OrganizationalUnitName, "KDE Connect");
        let certificate = parameters.self_signed(&key)?.der().to_vec();
        Ok(Self {
            device_id,
            certificate,
            private_key: key.serialize_der(),
        })
    }

    pub(crate) fn check(&self) -> Result<(), IdentityError> {
        if certificate::belongs_to(&self.certificate, &self.device_id) {
            Ok(())
        } else {
            Err(IdentityError::Mismatch)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_identity_owns_its_certificate_and_hides_its_key() -> Result<(), IdentityError> {
        let identity = Identity::generate(SystemTime::now())?;
        identity.check()?;
        assert!(!format!("{identity:?}").contains("private_key"));
        let other = Identity::generate(SystemTime::now())?;
        let swapped = Identity {
            certificate: other.certificate,
            ..identity
        };
        assert!(matches!(swapped.check(), Err(IdentityError::Mismatch)));
        Ok(())
    }
}
