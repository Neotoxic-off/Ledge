//! Cuts a connection into lines of bounded length.

use std::io;
use std::mem;

use super::channel::Channel;
use super::timed::Wait;

const READ_BYTES: usize = 4096;

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Line {
    Complete(Vec<u8>),
    /// The line was longer than allowed and is skipped.
    TooLong,
}

#[derive(Default)]
pub(crate) struct LineReader {
    buffer: Vec<u8>,
    /// Bytes of `buffer` that are known to hold no new line.
    searched: usize,
    is_skipping: bool,
}

impl LineReader {
    /// Asks `max_bytes` again after each read, because it grows when the phone gets paired meanwhile.
    pub(crate) fn next(
        &mut self,
        channel: &Channel,
        max_bytes: impl Fn() -> usize,
        wait: Wait,
    ) -> io::Result<Line> {
        let mut bytes = [0; READ_BYTES];
        loop {
            if let Some(line) = self.take_line(max_bytes()) {
                return Ok(line);
            }
            let count = channel.read(&mut bytes, wait)?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.buffer.extend_from_slice(&bytes[..count]);
        }
    }

    fn take_line(&mut self, max_bytes: usize) -> Option<Line> {
        while let Some(line) = self.cut_at_new_line() {
            if !mem::take(&mut self.is_skipping) {
                return Some(if line.len() > max_bytes {
                    Line::TooLong
                } else {
                    Line::Complete(line)
                });
            }
        }
        if self.buffer.len() <= max_bytes {
            return None;
        }
        self.buffer = Vec::new();
        self.searched = 0;
        let was_skipping = mem::replace(&mut self.is_skipping, true);
        (!was_skipping).then_some(Line::TooLong)
    }

    fn cut_at_new_line(&mut self) -> Option<Vec<u8>> {
        let Some(offset) = self.buffer[self.searched..]
            .iter()
            .position(|&byte| byte == b'\n')
        else {
            self.searched = self.buffer.len();
            return None;
        };
        let rest = self.buffer.split_off(self.searched + offset + 1);
        self.searched = 0;
        Some(mem::replace(&mut self.buffer, rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_line_is_skipped_once_and_the_next_ones_are_kept() {
        let mut lines = LineReader::default();
        let mut feed = |bytes: &[u8]| {
            lines.buffer.extend_from_slice(bytes);
            lines.take_line(5)
        };
        assert_eq!(feed(b"ab"), None);
        assert_eq!(feed(b"c\nde"), Some(Line::Complete(b"abc\n".to_vec())));
        assert_eq!(feed(b"fghi"), Some(Line::TooLong));
        assert_eq!(feed(b"jklmnopq"), None);
        assert_eq!(feed(b"r\nok\n"), Some(Line::Complete(b"ok\n".to_vec())));
        assert_eq!(feed(b"12345678\nz\n"), Some(Line::TooLong));
        assert_eq!(feed(b""), Some(Line::Complete(b"z\n".to_vec())));
    }
}
