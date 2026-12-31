//! Base addresses of HTTP services, checked once when they are made.

use std::net::IpAddr;

use ureq::http::Uri;

use crate::{Error, Result};

/// The base address of a service: `https`, or plain `http` on this computer only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecureUrl(String);

impl SecureUrl {
    /// # Errors
    /// When `url` is malformed or would send data unencrypted over the network.
    pub fn parse(url: &str) -> Result<Self> {
        let uri = parse_uri(url)?;
        match uri.scheme_str() {
            Some("https") => Ok(Self(without_trailing_slash(url))),
            Some("http") if is_loopback(&uri) => Ok(Self(without_trailing_slash(url))),
            _ => Err(Error::InvalidInput("the address must use https")),
        }
    }

    pub(crate) fn join(&self, path: &str) -> String {
        format!("{}{path}", self.0)
    }
}

/// The base address of a program on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopbackUrl(String);

impl LoopbackUrl {
    /// # Errors
    /// When `url` is malformed or names another computer.
    pub fn parse(url: &str) -> Result<Self> {
        let uri = parse_uri(url)?;
        if matches!(uri.scheme_str(), Some("http" | "https")) && is_loopback(&uri) {
            Ok(Self(without_trailing_slash(url)))
        } else {
            Err(Error::InvalidInput("the address must be on this computer"))
        }
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn join(&self, path: &str) -> String {
        format!("{}{path}", self.0)
    }
}

pub(crate) fn parse_uri(url: &str) -> Result<Uri> {
    url.parse()
        .map_err(|_| Error::InvalidInput("the address is not a valid URL"))
}

fn without_trailing_slash(url: &str) -> String {
    url.trim_end_matches('/').to_owned()
}

fn is_loopback(uri: &Uri) -> bool {
    let host = uri.host().unwrap_or_default();
    let address = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || address
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::{LoopbackUrl, SecureUrl};

    #[test]
    fn loopback_url_accepts_this_computer() {
        for url in [
            "http://127.0.0.1:8080/",
            "http://localhost:9091",
            "http://[::1]:80",
            "https://localhost",
        ] {
            assert!(LoopbackUrl::parse(url).is_ok(), "{url}");
        }
    }

    #[test]
    fn loopback_url_refuses_everything_else() {
        for url in [
            "http://192.168.1.2:8080",
            "http://127.0.0.1@example.com/",
            "http://localhost.example.com",
            "ftp://127.0.0.1",
            "127.0.0.1:8080",
            "",
        ] {
            assert!(LoopbackUrl::parse(url).is_err(), "{url}");
        }
    }

    #[test]
    fn secure_url_refuses_plain_http_outside_this_computer() {
        assert!(SecureUrl::parse("https://example.com").is_ok());
        assert!(SecureUrl::parse("http://127.0.0.1:1").is_ok());
        assert!(SecureUrl::parse("http://example.com").is_err());
    }
}
