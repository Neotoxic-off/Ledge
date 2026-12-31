//! Text on the clipboard, with a private mode for login codes.

mod session;

use std::{thread, time::Duration};

use windows::{
    Win32::System::{
        DataExchange::{GetClipboardSequenceNumber, RegisterClipboardFormatW},
        Ole::CF_UNICODETEXT,
    },
    core::{PCWSTR, w},
};

use crate::{Result, interop::last_error};
use session::{Format, Session, clear, read, write};

const TEXT: Format = Format(CF_UNICODETEXT.0 as u32);
/// Clipboard managers skip an entry that carries this format, whatever its content.
const NO_MONITORING: PCWSTR = w!("ExcludeClipboardContentFromMonitorProcessing");
/// Zero keeps the entry out of Win+V.
const HISTORY_ALLOWED: PCWSTR = w!("CanIncludeInClipboardHistory");
/// Zero keeps the entry on this computer.
const CLOUD_ALLOWED: PCWSTR = w!("CanUploadToCloudClipboard");
const PRIVACY_FORMATS: [PCWSTR; 3] = [NO_MONITORING, HISTORY_ALLOWED, CLOUD_ALLOWED];
/// The DWORD zero.
const NO: [u8; 4] = [0; 4];

/// The text on the clipboard, or `None` when it holds something else.
///
/// # Errors
/// Fails when another program keeps the clipboard open.
pub fn text() -> Result<Option<String>> {
    let bytes = read(&Session::open()?, TEXT)?;
    Ok(bytes.map(|bytes| decode(&bytes)))
}

/// Like [`text`], but `None` too when the program that copied it, such as a password manager, asks
/// that it stays on this computer.
///
/// # Errors
/// Fails when another program keeps the clipboard open.
pub fn text_to_share() -> Result<Option<String>> {
    let session = Session::open()?;
    // Its presence is enough, whatever it holds.
    if read(&session, register(NO_MONITORING)?)?.is_some() {
        return Ok(None);
    }
    for name in [HISTORY_ALLOWED, CLOUD_ALLOWED] {
        let answer = read(&session, register(name)?)?;
        if answer.is_some_and(|answer| answer.starts_with(&NO)) {
            return Ok(None);
        }
    }
    Ok(read(&session, TEXT)?.map(|bytes| decode(&bytes)))
}

/// Replaces the content of the clipboard.
///
/// # Errors
/// Fails when another program keeps the clipboard open.
pub fn set_text(text: &str) -> Result<()> {
    let mut session = Session::open()?;
    clear(&mut session)?;
    write(&mut session, TEXT, &encode(text))
}

/// Copies a secret that stays out of the clipboard history and of the cloud. It is cleared after
/// `lifetime`, unless something else was copied since or Ledge has closed.
///
/// # Errors
/// Fails when another program keeps the clipboard open.
pub fn set_secret(secret: &str, lifetime: Duration) -> Result<()> {
    let formats = PRIVACY_FORMATS
        .into_iter()
        .map(register)
        .collect::<Result<Vec<_>>>()?;
    let secret = encode(secret);
    let mut session = Session::open()?;
    clear(&mut session)?;
    // The marks go first: the secret must never be on the clipboard without them.
    for format in formats {
        write(&mut session, format, &NO)?;
    }
    write(&mut session, TEXT, &secret)?;
    drop(session);
    let Some(version) = version_holding(&secret)? else {
        return Ok(());
    };
    thread::spawn(move || {
        thread::sleep(lifetime);
        if let Err(error) = clear_if_unchanged(version) {
            eprintln!("ledge: cannot clear the copied code: {error}");
        }
    });
    Ok(())
}

/// The current version, or `None` when another program already replaced `content`. Windows adds
/// formats of its own when the clipboard closes, so the version is only known after that.
fn version_holding(content: &[u8]) -> Result<Option<Version>> {
    let session = Session::open()?;
    let held = read(&session, TEXT)?;
    // No other program can copy while the session is open.
    Ok(held
        .filter(|held| held.starts_with(content))
        .map(|_| Version::current()))
}

/// Changes each time something is copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version(u32);

impl Version {
    #[must_use]
    pub fn current() -> Self {
        // SAFETY: takes no argument and only reads.
        Self(unsafe { GetClipboardSequenceNumber() })
    }
}

fn clear_if_unchanged(expected: Version) -> Result<()> {
    if Version::current() != expected {
        return Ok(());
    }
    let mut session = Session::open()?;
    // Another program may have copied something before the clipboard was opened.
    if Version::current() == expected {
        clear(&mut session)?;
    }
    Ok(())
}

fn register(name: PCWSTR) -> Result<Format> {
    // SAFETY: every name used here is a static null-terminated string.
    match unsafe { RegisterClipboardFormatW(name) } {
        0 => Err(last_error()),
        format => Ok(Format(format)),
    }
}

fn encode(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_ne_bytes)
        .collect()
}

fn decode(bytes: &[u8]) -> String {
    let (pairs, _) = bytes.as_chunks();
    let units: Vec<u16> = pairs
        .iter()
        .map(|pair| u16::from_ne_bytes(*pair))
        .take_while(|&unit| unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use windows::Win32::System::StationsAndDesktops::{
        CreateDesktopW, CreateWindowStationW, DESKTOP_CONTROL_FLAGS, SetProcessWindowStation,
        SetThreadDesktop,
    };

    use super::*;

    const ALL_ACCESS: u32 = 0x1000_0000;
    const LIFETIME: Duration = Duration::from_millis(300);
    const DEADLINE: Duration = Duration::from_secs(3);

    /// Moves this process to a window station of its own: the user's clipboard is never touched.
    fn use_private_clipboard() -> Result<()> {
        // SAFETY: a null name creates a private station, kept until the process ends.
        let station = unsafe { CreateWindowStationW(PCWSTR::null(), 0, ALL_ACCESS, None) }?;
        // SAFETY: the station was just created with full access.
        unsafe { SetProcessWindowStation(station) }?;
        let name = w!("LedgeTest");
        let device = PCWSTR::null();
        let flags = DESKTOP_CONTROL_FLAGS(0);
        // SAFETY: the name is static, and the desktop is kept until the process ends.
        let desktop = unsafe { CreateDesktopW(name, device, None, flags, ALL_ACCESS, None) }?;
        // SAFETY: this thread has no window yet.
        unsafe { SetThreadDesktop(desktop) }?;
        Ok(())
    }

    fn is_emptied_in_time() -> Result<bool> {
        let start = Instant::now();
        while text()?.is_some() {
            if start.elapsed() > DEADLINE {
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(20));
        }
        Ok(true)
    }

    // A single test: the window station belongs to the whole process.
    #[test]
    fn secret_is_marked_private_and_cleared_only_while_unchanged() -> Result<()> {
        use_private_clipboard()?;
        // An earlier run may have left something there.
        clear(&mut Session::open()?)?;
        assert_eq!(text()?, None);
        set_text("h\u{e9}llo \u{1F600}")?;
        assert_eq!(text()?.as_deref(), Some("h\u{e9}llo \u{1F600}"));

        set_secret("123456", LIFETIME)?;
        assert_eq!(text()?.as_deref(), Some("123456"));
        for name in PRIVACY_FORMATS {
            let value = read(&Session::open()?, register(name)?)?;
            assert!(value.is_some_and(|value| value.starts_with(&NO)));
        }
        assert_eq!(text_to_share()?, None);
        assert!(is_emptied_in_time()?);

        set_secret("654321", LIFETIME)?;
        set_text("newer")?;
        thread::sleep(LIFETIME * 2);
        assert_eq!(text()?.as_deref(), Some("newer"));
        assert_eq!(text_to_share()?.as_deref(), Some("newer"));
        clear(&mut Session::open()?)?;
        Ok(())
    }
}
