//! Cuts the byte stream into whole IMAP responses, with every size checked before memory is used.

use std::{
    io::{self, Read},
    ops::Range,
};

use crate::{Error, Result};

/// Longest literal accepted, which is also the part of a mail that Ledge asks for.
pub(super) const MAX_LITERAL_BYTES: usize = 2 * 1024 * 1024;
/// All the bytes of one response outside its literals.
const MAX_TEXT_BYTES: usize = 64 * 1024;
const MAX_RESPONSE_BYTES: usize = MAX_LITERAL_BYTES + MAX_TEXT_BYTES;
/// `imap-proto` recurses on nested lists. No response that Ledge asks for needs more than a few.
const MAX_LISTS: usize = 16;
const READ_BYTES: usize = 8 * 1024;
const LINE_END: &[u8] = b"\r\n";
const DECIMAL: usize = 10;

/// Keeps a response cut by a read timeout until the rest arrives.
#[derive(Default)]
pub(super) struct ResponseReader {
    buffer: Vec<u8>,
}

struct Frame {
    length: usize,
    /// Everything but the literals and line ends.
    text: Vec<Range<usize>>,
}

impl ResponseReader {
    pub(super) fn read(&mut self, stream: &mut impl Read) -> Result<Vec<u8>> {
        loop {
            if let Some(frame) = find_frame(&self.buffer)? {
                let rest = self.buffer.split_off(frame.length);
                let mut response = std::mem::replace(&mut self.buffer, rest);
                clean_text(&mut response, &frame.text)?;
                return Ok(response);
            }
            let mut chunk = [0; READ_BYTES];
            match stream.read(&mut chunk) {
                Ok(0) => return Err(Error::Closed),
                Ok(read) => self.buffer.extend(&chunk[..read]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
}

/// The first response of `buffer`, or `None` when more bytes are needed.
fn find_frame(buffer: &[u8]) -> Result<Option<Frame>> {
    let mut start = 0;
    let mut text_bytes = 0;
    let mut text = Vec::new();
    while let Some(rest) = buffer.get(start..) {
        let line_length = rest
            .windows(LINE_END.len())
            .position(|pair| pair == LINE_END);
        text_bytes += line_length.unwrap_or(rest.len());
        if text_bytes > MAX_TEXT_BYTES {
            return Err(Error::TooLarge("the mail server answer"));
        }
        let Some(line_length) = line_length else {
            return Ok(None);
        };
        let line = start..start + line_length;
        let next = line.end + LINE_END.len();
        text.push(line.clone());
        let Some(literal) = literal_length(&buffer[line])? else {
            return Ok(Some(Frame { length: next, text }));
        };
        start = next + literal;
        if start > MAX_RESPONSE_BYTES {
            return Err(Error::TooLarge("the mail"));
        }
    }
    Ok(None)
}

/// The size announced by a line that ends with `{size}`.
fn literal_length(line: &[u8]) -> Result<Option<usize>> {
    let digits = line
        .strip_suffix(b"}")
        .and_then(|line| line.rsplit(|byte| *byte == b'{').next())
        .filter(|digits| !digits.is_empty() && digits.iter().all(u8::is_ascii_digit));
    let Some(digits) = digits else {
        return Ok(None);
    };
    let length = digits.iter().fold(0_usize, |length, digit| {
        length
            .saturating_mul(DECIMAL)
            .saturating_add(usize::from(digit - b'0'))
    });
    if length > MAX_LITERAL_BYTES {
        return Err(Error::TooLarge("the mail"));
    }
    Ok(Some(length))
}

/// IMAP text is ASCII. `imap-proto` rejects a whole response for one other byte, so those become `?`.
fn clean_text(response: &mut [u8], text: &[Range<usize>]) -> Result<()> {
    let mut lists = 0;
    for range in text {
        for byte in &mut response[range.clone()] {
            if *byte == 0 || !byte.is_ascii() {
                *byte = b'?';
            }
            lists += usize::from(*byte == b'(');
        }
    }
    if lists > MAX_LISTS {
        return Err(Error::TooLarge("the mail server answer"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use imap_proto::Response;
    use proptest::prelude::*;

    use super::{MAX_LISTS, MAX_LITERAL_BYTES, MAX_TEXT_BYTES, ResponseReader};
    use crate::{Error, test_http::TestResult};

    #[test]
    fn read_cuts_responses_and_keeps_literals() -> TestResult {
        let mut stream: &[u8] = b"* 1 FETCH (BODY[] {6}\r\na\r\n\xE9)b)\r\n* OK \xE9\r\nrest";
        let mut reader = ResponseReader::default();
        let fetch = b"* 1 FETCH (BODY[] {6}\r\na\r\n\xE9)b)\r\n";
        assert_eq!(reader.read(&mut stream)?, fetch);
        assert_eq!(reader.read(&mut stream)?, b"* OK ?\r\n");
        assert!(matches!(reader.read(&mut stream), Err(Error::Closed)));
        Ok(())
    }

    #[test]
    fn read_refuses_oversized_answers() {
        let filler = "a".repeat(MAX_LITERAL_BYTES);
        for input in [
            format!("* 1 FETCH (BODY[] {{{}}}\r\n", MAX_LITERAL_BYTES + 1),
            format!("* 1 FETCH (BODY[] {{{}}}\r\n", "9".repeat(40)),
            format!(
                "* 1 FETCH (A {{{MAX_LITERAL_BYTES}}}\r\n{filler} B {{{MAX_LITERAL_BYTES}}}\r\n"
            ),
            "a".repeat(MAX_TEXT_BYTES + 1),
            format!("* 1 FETCH {}\r\n", "(".repeat(MAX_LISTS + 1)),
        ] {
            let result = ResponseReader::default().read(&mut input.as_bytes());
            assert!(matches!(result, Err(Error::TooLarge(_))));
        }
    }

    proptest! {
        #[test]
        fn garbage_never_panics(
            bytes in proptest::collection::vec(any::<u8>(), 0..200),
            text in r#"(\* |[0-9]{1,3} |FETCH |LIST |OK |\(|\)|\[|\]|"|\{[0-9]{1,2}\}|\r\n|BODY|\\Seen|é| ){0,40}\r\n"#,
        ) {
            for mut stream in [bytes.as_slice(), text.as_bytes()] {
                let mut reader = ResponseReader::default();
                while let Ok(response) = reader.read(&mut stream) {
                    let _parsed = Response::parse(&response);
                }
            }
        }
    }
}
