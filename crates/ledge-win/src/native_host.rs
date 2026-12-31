//! Tells the browsers which program their extension may talk to.

use std::path::Path;

use windows::{
    Win32::System::Registry::RRF_RT_REG_SZ,
    core::{HSTRING, PCWSTR},
};

use crate::{Result, registry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Chrome,
    Edge,
    Firefox,
}

impl Browser {
    pub const ALL: [Self; 3] = [Self::Chrome, Self::Edge, Self::Firefox];

    fn key(self, host: &str) -> HSTRING {
        let vendor = match self {
            Self::Chrome => r"Google\Chrome",
            Self::Edge => r"Microsoft\Edge",
            Self::Firefox => "Mozilla",
        };
        HSTRING::from(format!(r"Software\{vendor}\NativeMessagingHosts\{host}"))
    }
}

/// Registers the manifest of a host, for the current user only.
///
/// # Errors
/// Fails when the registry cannot be written.
pub fn register(browser: Browser, host: &str, manifest: &Path) -> Result<()> {
    let key = browser.key(host);
    let manifest = manifest.to_string_lossy();
    registry::write_text(PCWSTR(key.as_ptr()), &HSTRING::new(), &manifest)
}

/// # Errors
/// Fails when the registry cannot be written.
pub fn unregister(browser: Browser, host: &str) -> Result<()> {
    registry::delete_key(&browser.key(host))
}

/// # Errors
/// Fails when the registry cannot be read.
pub fn is_registered(browser: Browser, host: &str) -> Result<bool> {
    let key = browser.key(host);
    let manifest = registry::read(PCWSTR(key.as_ptr()), &HSTRING::new(), RRF_RT_REG_SZ)?;
    Ok(manifest.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_is_registered_then_forgotten() -> Result<()> {
        let host = "com.ledge.test";
        let written = register(
            Browser::Chrome,
            host,
            Path::new(r"C:\Ledge.Test\missing.json"),
        )
        .and_then(|()| is_registered(Browser::Chrome, host));
        unregister(Browser::Chrome, host)?;
        unregister(Browser::Chrome, host)?;
        assert!(written?);
        assert!(!is_registered(Browser::Chrome, host)?);
        Ok(())
    }
}
