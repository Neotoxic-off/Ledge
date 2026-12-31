//! SHA-256 digests as GitHub writes them: `sha256:` and 64 hexadecimal digits.

use ring::digest;

const PREFIX: &str = "sha256:";
const DIGEST_BYTES: usize = 32;
const HEX_DIGITS_PER_BYTE: usize = 2;
const HEXADECIMAL: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Sha256([u8; DIGEST_BYTES]);

impl Sha256 {
    pub(super) fn parse(text: &str) -> Option<Self> {
        let hex = text.strip_prefix(PREFIX)?.as_bytes();
        if hex.len() != DIGEST_BYTES * HEX_DIGITS_PER_BYTE {
            return None;
        }
        let bytes: Vec<u8> = hex
            .chunks(HEX_DIGITS_PER_BYTE)
            .map(parse_byte)
            .collect::<Option<_>>()?;
        bytes.try_into().ok().map(Self)
    }
}

fn parse_byte(digits: &[u8]) -> Option<u8> {
    let value = digits.iter().try_fold(0, |value, digit| {
        Some(value * HEXADECIMAL + char::from(*digit).to_digit(HEXADECIMAL)?)
    })?;
    u8::try_from(value).ok()
}

/// Computes the digest of data that comes in parts.
pub(super) struct Hasher(digest::Context);

impl Hasher {
    pub(super) fn new() -> Self {
        Self(digest::Context::new(&digest::SHA256))
    }

    pub(super) fn update(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    pub(super) fn matches(self, expected: Sha256) -> bool {
        self.0.finish().as_ref() == expected.0
    }
}

#[cfg(test)]
mod tests {
    use super::{Hasher, Sha256};
    use crate::test_http::TestResult;

    const OF_ABC: &str = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn the_digest_of_the_standard_example_matches() -> TestResult {
        let expected = Sha256::parse(OF_ABC).ok_or("not a digest")?;
        for (parts, matches) in [(["a", "bc"], true), (["a", "bd"], false)] {
            let mut hasher = Hasher::new();
            for part in parts {
                hasher.update(part.as_bytes());
            }
            assert_eq!(hasher.matches(expected), matches);
        }
        Ok(())
    }

    #[test]
    fn parse_refuses_other_shapes() {
        let not_hexadecimal = OF_ABC.replace("ba78", "zz78");
        let other_kind = OF_ABC.replace("sha256", "sha512");
        let too_long = format!("{OF_ABC}00");
        for text in ["", "sha256:", &not_hexadecimal, &other_kind, &too_long] {
            assert_eq!(Sha256::parse(text), None, "{text}");
        }
    }
}
