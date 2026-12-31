//! HTTP settings shared by every client of the crate.

use std::{io::Read, time::Duration};

use ureq::{Agent, Body, Proxy, http::Response, tls::TlsConfig};

use ledge_tls::ring_provider;

use crate::{Bytes, Error, Result};

const TIMEOUT: Duration = Duration::from_secs(15);
const USER_AGENT: &str = "desktop-client/1.0";
/// A redirect could leave the host that was checked.
const MAX_REDIRECTS: u32 = 0;

pub(crate) fn internet_agent() -> Agent {
    agent(Proxy::try_from_env())
}

/// Ignores the proxy settings: these requests must stay on this computer.
pub(crate) fn loopback_agent() -> Agent {
    agent(None)
}

fn agent(proxy: Option<Proxy>) -> Agent {
    Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .max_redirects(MAX_REDIRECTS)
        .http_status_as_error(false)
        .user_agent(USER_AGENT)
        .proxy(proxy)
        .tls_config(tls_config())
        .build()
        .into()
}

/// `ureq` has no cryptography of its own here, so it gets the one that the mail client uses.
fn tls_config() -> TlsConfig {
    TlsConfig::builder()
        .unversioned_rustls_crypto_provider(ring_provider())
        .build()
}

/// The body of a successful answer, refused when it is larger than `cap`.
pub(crate) fn read_success(response: Response<Body>, cap: Bytes) -> Result<Vec<u8>> {
    if !response.status().is_success() {
        return Err(Error::Status(response.status()));
    }
    read_body(response, cap)
}

/// The body of any answer, for services that explain their refusals in it.
pub(crate) fn read_body(mut response: Response<Body>, cap: Bytes) -> Result<Vec<u8>> {
    let mut content = Vec::new();
    // The reader gives decompressed bytes, so the cap also stops compression bombs.
    let read = response
        .body_mut()
        .as_reader()
        .take(cap.0 + 1)
        .read_to_end(&mut content)?;
    if read as u64 > cap.0 {
        return Err(Error::TooLarge("the HTTP answer"));
    }
    Ok(content)
}

/// A header with visible ASCII characters only, otherwise `None`.
pub(crate) fn header<'a>(response: &'a Response<Body>, name: &str) -> Option<&'a str> {
    response.headers().get(name)?.to_str().ok()
}

#[cfg(test)]
mod tests {
    use super::internet_agent;
    use crate::test_http::{FakeHttp, TestResult};

    /// Without cryptography the error would be `Tls`. Here the handshake starts, and the server ends it.
    #[test]
    fn an_https_agent_speaks_tls() -> TestResult {
        let server = FakeHttp::start(vec![String::new()])?;
        let url = server.base_url.replace("http:", "https:");
        let result = internet_agent().get(url).call();
        assert!(matches!(result, Err(ureq::Error::Io(_))), "{result:?}");
        Ok(())
    }
}
