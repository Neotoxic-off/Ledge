//! Torrent programs on this computer.

mod qbittorrent;
mod transmission;

use serde::de::DeserializeOwned;
use ureq::{Body, http::Response};

use crate::{Bytes, Error, Result, TransferId, http};

pub use qbittorrent::QBittorrent;
pub use transmission::Transmission;

const MAX_ANSWER: Bytes = Bytes(8 * 1024 * 1024);
const MAX_TRANSFERS: usize = 1_000;

/// The hash of one torrent. The programs also take words such as `all`, which must never pass.
fn hash_of(id: &TransferId) -> Result<&str> {
    let hash = id.as_str();
    if !hash.is_empty() && hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(hash)
    } else {
        Err(Error::InvalidInput("this is not the hash of a torrent"))
    }
}

fn parse_answer<T: DeserializeOwned>(response: Response<Body>) -> Result<T> {
    let content = http::read_success(response, MAX_ANSWER)?;
    serde_json::from_slice(&content)
        .map_err(|_| Error::Protocol("the torrent list is not valid JSON"))
}
