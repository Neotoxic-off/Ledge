//! What Ledge reads in X.509 certificates.

use std::fmt;

use ring::digest::{SHA256, digest};
use x509_parser::prelude::{FromDer, X509Certificate};

use super::device_id::DeviceId;

/// Half of the 8 characters KDE Connect shows.
const KEY_BYTES: usize = 4;

/// The 8 characters both screens show during pairing. The user must check that they are equal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerificationKey(String);

impl VerificationKey {
    /// SHA-256 of the two DER `SubjectPublicKeyInfo`, the greater one first, then the timestamp in decimal.
    pub(crate) fn new(own: &[u8], peer: &[u8], timestamp_seconds: i64) -> Option<Self> {
        let mut keys = [public_key(own)?, public_key(peer)?];
        keys.sort_by(|a, b| b.cmp(a));
        let message = [keys.concat(), timestamp_seconds.to_string().into_bytes()].concat();
        Some(Self(
            hexadecimal(&digest(&SHA256, &message).as_ref()[..KEY_BYTES]).to_uppercase(),
        ))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for VerificationKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Whether `id` is the only common name of the certificate.
pub(crate) fn belongs_to(certificate: &[u8], id: &DeviceId) -> bool {
    parse(certificate).is_some_and(|parsed| {
        let mut names = parsed.subject().iter_common_name();
        let first = names.next().and_then(|name| name.as_str().ok());
        first == Some(id.as_str()) && names.next().is_none()
    })
}

pub(super) fn hexadecimal(bytes: &[u8]) -> String {
    let digits = bytes.iter().flat_map(|byte| [byte >> 4, byte & 0xF]);
    digits
        .filter_map(|digit| char::from_digit(digit.into(), 16))
        .collect()
}

fn parse(certificate: &[u8]) -> Option<X509Certificate<'_>> {
    let (rest, parsed) = X509Certificate::from_der(certificate).ok()?;
    rest.is_empty().then_some(parsed)
}

fn public_key(certificate: &[u8]) -> Option<Vec<u8>> {
    parse(certificate).map(|parsed| parsed.public_key().raw.to_vec())
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::super::{Identity, IdentityError};
    use super::*;

    #[test]
    fn verification_key_is_symmetric_and_depends_on_the_timestamp() -> Result<(), IdentityError> {
        let first = Identity::generate(SystemTime::now())?.certificate;
        let second = Identity::generate(SystemTime::now())?.certificate;
        let key = VerificationKey::new(&first, &second, 1_700_000_000);
        assert_eq!(key, VerificationKey::new(&second, &first, 1_700_000_000));
        assert_ne!(key, VerificationKey::new(&first, &second, 1_700_000_001));
        assert!(key.is_some_and(|shown| shown.as_str().len() == 8));
        assert_eq!(VerificationKey::new(&first, b"junk", 0), None);
        Ok(())
    }
}
