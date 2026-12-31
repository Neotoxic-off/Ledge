//! Native-messaging host side of the browser extension in `extension/`.

use std::io::{self, Read, Write};

use serde::Deserialize;
use serde_json::json;

use crate::{Error, Order, Result, Transfer, TransferId};

/// Name of the native host that the extension opens.
pub const HOST_NAME: &str = "com.ledge.downloads";

const MAX_MESSAGE_BYTES: u32 = 1024 * 1024;
const MAX_TRANSFERS: usize = 200;
const LENGTH_BYTES: usize = size_of::<u32>();

/// What the extension sends.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum BrowserMessage {
    /// Every running or paused download, and once each one that just ended.
    Downloads {
        items: Vec<Transfer>,
    },
    Answer(OrderAnswer),
}

/// What the extension did with an order.
#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct OrderAnswer {
    pub id: TransferId,
    pub order: Order,
    /// False when the browser refused, or when the extension did not report this download.
    #[serde(rename = "accepted")]
    pub is_accepted: bool,
}

/// Gives every message to `on_message` until the browser closes the stream, which it does when no download is left.
///
/// # Errors
/// When a message is malformed or larger than 1 MiB, or when `on_message` fails.
pub fn relay(
    reader: &mut impl Read,
    mut on_message: impl FnMut(BrowserMessage) -> Result<()>,
) -> Result<()> {
    while let Some(message) = read_message(reader)? {
        on_message(parse(&message)?)?;
    }
    Ok(())
}

/// Asks the extension to act on one download that it reported.
///
/// # Errors
/// When the write fails.
pub fn send_order(writer: &mut impl Write, id: &TransferId, order: Order) -> Result<()> {
    let message = json!({ "type": "order", "order": order, "id": id });
    write_message(writer, message.to_string().as_bytes())
}

/// Reads one frame: a 32-bit little-endian length, then the JSON. `None` when the stream ended.
///
/// # Errors
/// When the frame is cut or larger than 1 MiB.
pub fn read_message(reader: &mut impl Read) -> Result<Option<Vec<u8>>> {
    let header = read_up_to(reader, LENGTH_BYTES as u64)?;
    if header.is_empty() {
        return Ok(None);
    }
    let header: [u8; LENGTH_BYTES] = header.try_into().map_err(|_| cut_frame())?;
    let length = u32::from_le_bytes(header);
    if length > MAX_MESSAGE_BYTES {
        return Err(Error::TooLarge("the browser message"));
    }
    let message = read_up_to(reader, u64::from(length))?;
    if message.len() as u64 == u64::from(length) {
        Ok(Some(message))
    } else {
        Err(cut_frame())
    }
}

/// Writes one frame in the same format.
///
/// # Errors
/// When `message` is larger than 1 MiB or the write fails.
pub fn write_message(writer: &mut impl Write, message: &[u8]) -> Result<()> {
    let length = u32::try_from(message.len())
        .ok()
        .filter(|length| *length <= MAX_MESSAGE_BYTES)
        .ok_or(Error::TooLarge("the browser message"))?;
    writer.write_all(&length.to_le_bytes())?;
    writer.write_all(message)?;
    Ok(writer.flush()?)
}

fn read_up_to(reader: &mut impl Read, length: u64) -> io::Result<Vec<u8>> {
    let mut content = Vec::new();
    reader.take(length).read_to_end(&mut content)?;
    Ok(content)
}

fn cut_frame() -> Error {
    Error::Io(io::ErrorKind::UnexpectedEof.into())
}

fn parse(message: &[u8]) -> Result<BrowserMessage> {
    let mut parsed = serde_json::from_slice(message)
        .map_err(|_| Error::Protocol("the browser message is neither a list nor an answer"))?;
    if let BrowserMessage::Downloads { items } = &mut parsed {
        items.truncate(MAX_TRANSFERS);
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{
        BrowserMessage, MAX_MESSAGE_BYTES, OrderAnswer, read_message, relay, send_order,
        write_message,
    };
    use crate::{Bytes, Error, Order, TransferId, TransferState, test_http::TestResult};

    const DOWNLOAD: &[u8] = br#"{"type":"downloads","items":[{"id":"7","name":"a\u202egpj.exe",
        "received":5,"total":null,"speed":2,"state":"paused"}]}"#;
    const NO_DOWNLOAD: &[u8] = br#"{"type":"downloads","items":[]}"#;

    #[test]
    fn relay_gives_every_list_until_the_end() -> TestResult {
        let mut stream = Vec::new();
        write_message(&mut stream, DOWNLOAD)?;
        write_message(&mut stream, NO_DOWNLOAD)?;
        let mut lists = Vec::new();
        relay(&mut stream.as_slice(), |message| {
            if let BrowserMessage::Downloads { items } = message {
                lists.push(items);
            }
            Ok(())
        })?;
        assert_eq!(lists.len(), 2);
        let transfer = &lists[0][0];
        assert_eq!(transfer.name.as_str(), "agpj.exe");
        assert_eq!((transfer.received, transfer.total), (Bytes(5), None));
        assert_eq!(transfer.state, TransferState::Paused);
        Ok(())
    }

    #[test]
    fn read_message_refuses_large_and_cut_frames() {
        let mut large: &[u8] = &(MAX_MESSAGE_BYTES + 1).to_le_bytes();
        assert!(matches!(read_message(&mut large), Err(Error::TooLarge(_))));
        for mut cut in [&[1_u8, 0][..], &[5, 0, 0, 0, b'{'][..]] {
            assert!(matches!(read_message(&mut cut), Err(Error::Io(_))));
        }
    }

    #[test]
    fn relay_refuses_an_unknown_message() -> TestResult {
        let unknown = [
            r#"{"type":"run","items":[]}"#,
            r#"{"type":"answer","order":"open","id":"7","accepted":true}"#,
            r#"{"type":"answer","order":"pause","id":7,"accepted":true}"#,
            r#"{"type":"answer","order":"pause","id":"7"}"#,
        ];
        for message in unknown {
            let mut stream = Vec::new();
            write_message(&mut stream, message.as_bytes())?;
            let result = relay(&mut stream.as_slice(), |_| Ok(()));
            assert!(matches!(result, Err(Error::Protocol(_))), "{message}");
        }
        Ok(())
    }

    #[test]
    fn relay_gives_the_answer_to_an_order() -> TestResult {
        let mut stream = Vec::new();
        let refusal = br#"{"type":"answer","order":"cancel","id":"7","accepted":false}"#;
        write_message(&mut stream, refusal)?;
        let mut answers = Vec::new();
        relay(&mut stream.as_slice(), |message| {
            if let BrowserMessage::Answer(answer) = message {
                answers.push(answer);
            }
            Ok(())
        })?;
        let expected = OrderAnswer {
            id: TransferId::new("7"),
            order: Order::Cancel,
            is_accepted: false,
        };
        assert_eq!(answers, [expected]);
        Ok(())
    }

    #[test]
    fn send_order_writes_what_the_extension_reads() -> TestResult {
        let mut stream = Vec::new();
        send_order(&mut stream, &TransferId::new("7"), Order::Pause)?;
        let message = read_message(&mut stream.as_slice())?.ok_or("no order")?;
        let order: serde_json::Value = serde_json::from_slice(&message)?;
        let expected = serde_json::json!({ "type": "order", "order": "pause", "id": "7" });
        assert_eq!(order, expected);
        Ok(())
    }

    proptest! {
        #[test]
        fn relay_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
            let _outcome = relay(&mut bytes.as_slice(), |_| Ok(()));
        }
    }
}
