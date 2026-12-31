//! Tells the browsers that their extension may start Ledge. Done only when the user asks.

use std::{env, fs, path::Path};

use anyhow::Context;
use ledge_core::switch::Switch;
use ledge_net::browser::HOST_NAME;
use ledge_win::native_host::{self, Browser};
use serde_json::json;

use crate::browser_host::{CHROMIUM_ORIGIN, FIREFOX_ID};

pub const fn name(browser: Browser) -> &'static str {
    match browser {
        Browser::Chrome => "Chrome",
        Browser::Edge => "Edge",
        Browser::Firefox => "Firefox",
    }
}

/// `folder` receives the manifest, which the browser reads each time it starts the host.
pub fn set(browser: Browser, switch: Switch, folder: &Path) -> anyhow::Result<()> {
    if !switch.is_on() {
        return Ok(native_host::unregister(browser, HOST_NAME)?);
    }
    let program = env::current_exe().context("cannot find the path of Ledge")?;
    let path = folder.join(format!("{HOST_NAME}.{}.json", name(browser).to_lowercase()));
    fs::write(&path, manifest(browser, &program))
        .with_context(|| format!("cannot write {}", path.display()))?;
    Ok(native_host::register(browser, HOST_NAME, &path)?)
}

pub fn registered() -> Vec<Browser> {
    let is_registered = |browser: &Browser| native_host::is_registered(*browser, HOST_NAME);
    Browser::ALL
        .into_iter()
        .filter(|browser| is_registered(browser).unwrap_or(false))
        .collect()
}

fn manifest(browser: Browser, program: &Path) -> String {
    let (key, extension) = match browser {
        Browser::Chrome | Browser::Edge => ("allowed_origins", CHROMIUM_ORIGIN),
        Browser::Firefox => ("allowed_extensions", FIREFOX_ID),
    };
    let mut manifest = json!({
        "name": HOST_NAME,
        "description": "Ledge",
        "path": program.to_string_lossy(),
        "type": "stdio",
    });
    manifest[key] = json!([extension]);
    manifest.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_browser_gets_the_key_it_knows() -> serde_json::Result<()> {
        let read = |browser| {
            serde_json::from_str::<serde_json::Value>(&manifest(browser, Path::new(r"C:\l.exe")))
        };
        let edge = read(Browser::Edge)?;
        assert_eq!(edge["allowed_origins"][0], CHROMIUM_ORIGIN);
        assert_eq!(edge["path"], r"C:\l.exe");
        assert_eq!(read(Browser::Firefox)?["allowed_extensions"][0], FIREFOX_ID);
        Ok(())
    }
}
