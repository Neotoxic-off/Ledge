//! Links that are safe to hand to the browser.

use std::net::Ipv6Addr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::sanitize::is_deceptive;

const MAX_LINK_CHARS: usize = 2048;
const SCHEME_END: &str = "://";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("only complete http and https links are accepted")]
pub struct LinkError;

/// An `http` or `https` link, with a host and no hidden parts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct WebLink(String);

impl WebLink {
    /// # Errors
    /// `LinkError` for another scheme, a missing host, a user name before the host, or unsafe characters.
    pub fn parse(input: &str) -> Result<Self, LinkError> {
        let link = input.trim();
        if link.chars().count() > MAX_LINK_CHARS || link.contains(is_unsafe) {
            return Err(LinkError);
        }
        let (scheme, rest) = link.split_once(SCHEME_END).ok_or(LinkError)?;
        let scheme = scheme.to_ascii_lowercase();
        if !matches!(scheme.as_str(), "http" | "https") || !is_authority(authority(rest)) {
            return Err(LinkError);
        }
        Ok(Self(format!("{scheme}{SCHEME_END}{rest}")))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The host and port, to show where the link goes.
    #[must_use]
    pub fn host(&self) -> &str {
        self.0
            .split_once(SCHEME_END)
            .map_or("", |(_, rest)| authority(rest))
    }
}

impl TryFrom<String> for WebLink {
    type Error = LinkError;

    fn try_from(value: String) -> Result<Self, LinkError> {
        Self::parse(&value)
    }
}

impl From<WebLink> for String {
    fn from(link: WebLink) -> Self {
        link.0
    }
}

/// Characters that could end the link early on a command line, or hide where it goes.
fn is_unsafe(c: char) -> bool {
    c.is_whitespace()
        || c.is_control()
        || is_deceptive(c)
        || matches!(c, '\\' | '"' | '<' | '>' | '`')
}

/// The part before the path: host and port.
fn authority(rest: &str) -> &str {
    rest.split(['/', '?', '#']).next().unwrap_or_default()
}

fn is_authority(authority: &str) -> bool {
    match authority.rsplit_once(':') {
        Some((host, port)) if !port.ends_with(']') => is_host(host) && port.parse::<u16>().is_ok(),
        _ => is_host(authority),
    }
}

fn is_host(host: &str) -> bool {
    if let Some(address) = host.strip_prefix('[') {
        return address
            .strip_suffix(']')
            .is_some_and(|address| address.parse::<Ipv6Addr>().is_ok());
    }
    let is_allowed = |c: char| c.is_alphanumeric() || matches!(c, '-' | '.' | '_');
    host.starts_with(char::is_alphanumeric) && host.chars().all(is_allowed)
}

/// The links of a text, in order, without the punctuation that follows them.
#[must_use]
pub fn find_links(text: &str) -> Vec<WebLink> {
    const TRAILING_PUNCTUATION: [char; 9] = ['.', ',', ';', ':', '!', '?', '\'', ')', ']'];
    text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
        .filter_map(|word| {
            let start = word.find("http://").or_else(|| word.find("https://"))?;
            WebLink::parse(word[start..].trim_end_matches(TRAILING_PUNCTUATION)).ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestResult;
    use proptest::prelude::*;

    #[test]
    fn safe_links_are_accepted() {
        let cases = [
            ("https://example.com/a?b=c#d", "example.com"),
            (" HTTP://localhost:8080 ", "localhost:8080"),
            ("https://[::1]:80/", "[::1]:80"),
            ("https://[::1]", "[::1]"),
            ("https://example.com?q=a@b", "example.com"),
        ];
        for (input, host) in cases {
            let link = WebLink::parse(input);
            assert_eq!(link.as_ref().map(WebLink::host), Ok(host), "{input}");
        }
    }

    #[test]
    fn other_links_are_refused() {
        let cases = [
            "javascript:alert(1)",
            "file:///C:/a.exe",
            "ms-settings://x",
            "https://",
            "https:///path",
            "https://google.com@evil.com",
            "https://evil.com\\@google.com",
            "https://a.com:99999",
            "https://[::1",
            "https://a b.com",
            "https://a.com/\u{202e}x",
            "https://a.com/\" --flag",
            "example.com",
            "",
        ];
        for input in cases {
            assert_eq!(WebLink::parse(input), Err(LinkError), "{input}");
        }
        assert_eq!(
            WebLink::parse(&format!("https://{}", "a".repeat(2048))),
            Err(LinkError)
        );
    }

    #[test]
    fn links_are_checked_when_loaded() -> TestResult {
        assert!(serde_json::from_str::<WebLink>("\"file:///c\"").is_err());
        let link: WebLink = serde_json::from_str("\"https://a.com\"")?;
        assert_eq!(serde_json::to_string(&link)?, "\"https://a.com\"");
        Ok(())
    }

    #[test]
    fn find_links_drops_trailing_punctuation() {
        let links = find_links("See (https://a.com/x), <http://b.org>. ftp://c.com");
        let links: Vec<&str> = links.iter().map(WebLink::as_str).collect();
        assert_eq!(links, ["https://a.com/x", "http://b.org"]);
    }

    proptest! {
        #[test]
        fn links_never_panic(input in any::<String>()) {
            for text in [format!("https://{input}"), input] {
                let links = find_links(&text);
                prop_assert!(links.iter().all(|link| !link.host().is_empty()));
            }
        }
    }
}
