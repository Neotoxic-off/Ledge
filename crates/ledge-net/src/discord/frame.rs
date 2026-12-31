//! Frames of the pipe: operation and length as 32-bit little-endian numbers, then JSON.

use crate::{Error, Result};

const MAX_PAYLOAD_BYTES: usize = 1024 * 1024;
const NUMBER_BYTES: usize = size_of::<u32>();
const HEADER_BYTES: usize = 2 * NUMBER_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
    Handshake,
    Message,
    Close,
    Ping,
    Pong,
    /// Not in the documentation, so ignored.
    Unknown(u32),
}

impl Operation {
    fn from_code(code: u32) -> Self {
        match code {
            0 => Self::Handshake,
            1 => Self::Message,
            2 => Self::Close,
            3 => Self::Ping,
            4 => Self::Pong,
            code => Self::Unknown(code),
        }
    }

    fn code(self) -> u32 {
        match self {
            Self::Handshake => 0,
            Self::Message => 1,
            Self::Close => 2,
            Self::Ping => 3,
            Self::Pong => 4,
            Self::Unknown(code) => code,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Frame {
    pub(super) operation: Operation,
    pub(super) payload: Vec<u8>,
}

impl Frame {
    pub(super) fn encode(&self) -> Result<Vec<u8>> {
        let length = u32::try_from(self.payload.len())
            .map_err(|_| Error::TooLarge("the Discord request"))?;
        let header = [self.operation.code().to_le_bytes(), length.to_le_bytes()].concat();
        Ok([header.as_slice(), &self.payload].concat())
    }

    /// Removes one whole frame from the front of `buffer`, `None` when more bytes are needed.
    pub(super) fn take_from(buffer: &mut Vec<u8>) -> Result<Option<Self>> {
        let Some((code, rest)) = buffer.split_first_chunk::<NUMBER_BYTES>() else {
            return Ok(None);
        };
        let Some((length, content)) = rest.split_first_chunk::<NUMBER_BYTES>() else {
            return Ok(None);
        };
        let operation = Operation::from_code(u32::from_le_bytes(*code));
        let length = usize::try_from(u32::from_le_bytes(*length))
            .ok()
            .filter(|length| *length <= MAX_PAYLOAD_BYTES)
            .ok_or(Error::TooLarge("the Discord message"))?;
        let Some(payload) = content.get(..length).map(<[u8]>::to_vec) else {
            return Ok(None);
        };
        buffer.drain(..HEADER_BYTES + length);
        Ok(Some(Self { operation, payload }))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Frame, Operation};
    use crate::{Error, test_http::TestResult};

    #[test]
    fn encode_follows_the_documented_layout() -> TestResult {
        let frame = Frame {
            operation: Operation::Handshake,
            payload: b"{}".to_vec(),
        };
        assert_eq!(frame.encode()?, b"\0\0\0\0\x02\0\0\0{}");
        Ok(())
    }

    #[test]
    fn take_from_refuses_a_large_frame() {
        let mut buffer = vec![0xFF; 8];
        let result = Frame::take_from(&mut buffer);
        assert!(matches!(result, Err(Error::TooLarge(_))));
    }

    proptest! {
        #[test]
        fn take_from_gives_back_what_was_encoded(
            code in 0_u32..6,
            payload in proptest::collection::vec(any::<u8>(), 0..64),
            rest in proptest::collection::vec(any::<u8>(), 0..12),
        ) {
            let frame = Frame { operation: Operation::from_code(code), payload };
            let encoded = frame.encode().map_err(|error| TestCaseError::fail(error.to_string()))?;
            let mut buffer = [encoded, rest.clone()].concat();
            let taken = Frame::take_from(&mut buffer);
            prop_assert!(matches!(taken, Ok(Some(ref found)) if *found == frame));
            prop_assert_eq!(buffer, rest);
        }
    }
}
