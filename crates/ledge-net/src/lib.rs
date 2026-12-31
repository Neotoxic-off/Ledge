//! Mail, Discord, lyrics, updates and download-progress clients of Ledge.
//!
//! Everything is blocking and runs on worker threads. Text that comes from outside leaves this crate as [`PlainText`],
//! which is capped and has no control or bidirectional characters.

mod base64;
pub mod browser;
mod credentials;
pub mod discord;
mod error;
mod http;
pub mod imap;
pub mod lyrics;
pub mod microsoft;
pub mod steam;
#[cfg(test)]
mod test_folder;
#[cfg(test)]
mod test_http;
mod text;
pub mod torrents;
mod transfer;
mod units;
pub mod updates;
mod url;

pub use credentials::{Login, Secret, UserName};
pub use error::{Error, Result, Retry};
pub use text::PlainText;
pub use transfer::{Order, Transfer, TransferId, TransferState};
pub use units::{Bytes, BytesPerSecond, UnixTime};
pub use url::{LoopbackUrl, SecureUrl};
