//! The input languages of the keyboard.

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Globalization::{
            GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SISO639LANGNAME,
            LOCALE_SLOCALIZEDDISPLAYNAME, LOCALE_SSHORTTIME,
        },
        System::Registry::RRF_RT_REG_SZ,
        UI::{
            Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL},
            WindowsAndMessaging::{
                GetWindowThreadProcessId, PostMessageW, WM_INPUTLANGCHANGEREQUEST,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::{
    Result,
    interop::text_until_zero,
    registry,
    windows_list::{self, WindowId},
};

/// `LOCALE_NAME_MAX_LENGTH`.
const NAME_CAPACITY: usize = 85;

/// Numbered from 1.
const CHOSEN_KEYBOARDS: PCWSTR = w!(r"Keyboard Layout\Preload");
const MOST_KEYBOARDS: u32 = 64;
/// The low word is the language, the rest is the keyboard.
const LANGUAGE: usize = 0xFFFF;

/// One of the keyboards the user installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputLanguage {
    layout: usize,
    /// Two or three letters, such as "FR".
    pub code: String,
    /// The name in the language of Windows, such as "French (France)".
    pub name: String,
}

impl InputLanguage {
    fn is_among(&self, languages: &[usize]) -> bool {
        languages.contains(&(self.layout & LANGUAGE))
    }
}

/// The installed input languages, in the order of Windows.
#[must_use]
pub fn installed() -> Vec<InputLanguage> {
    // SAFETY: without a buffer the call only counts.
    let count = unsafe { GetKeyboardLayoutList(None) };
    let mut layouts = vec![HKL::default(); usize::try_from(count).unwrap_or(0)];
    // SAFETY: the buffer outlives the call, which receives its length.
    let written = unsafe { GetKeyboardLayoutList(Some(&mut layouts)) };
    layouts.truncate(usize::try_from(written).unwrap_or(0));
    let mut languages: Vec<InputLanguage> = layouts.into_iter().map(describe).collect();
    let chosen = chosen();
    // Windows and other programs also load keyboards that the user never asked for.
    if languages.iter().any(|language| language.is_among(&chosen)) {
        languages.retain(|language| language.is_among(&chosen));
    }
    languages
}

/// The languages that the user added in the settings of Windows, by their number.
fn chosen() -> Vec<usize> {
    (1..=MOST_KEYBOARDS)
        .map_while(|place| {
            let name = HSTRING::from(place.to_string());
            registry::read(CHOSEN_KEYBOARDS, &name, RRF_RT_REG_SZ).ok()?
        })
        .filter_map(|value| usize::from_str_radix(&registry::text(&value), 16).ok())
        .map(|keyboard| keyboard & LANGUAGE)
        .collect()
}

/// The input language of the window in use.
#[must_use]
pub fn current() -> Option<InputLanguage> {
    let window = windows_list::foreground()?;
    // SAFETY: accepts any handle; no process id is asked for.
    let thread = unsafe { GetWindowThreadProcessId(window.handle(), None) };
    // SAFETY: takes no pointer; a thread that ended gives the default layout.
    let layout = unsafe { GetKeyboardLayout(thread) };
    (!layout.0.is_null()).then(|| describe(layout))
}

/// Asks a window to use this language from now on. The window may refuse.
///
/// # Errors
/// Fails when the window is gone or elevated.
pub fn switch(window: WindowId, language: &InputLanguage) -> Result<()> {
    let target: HWND = window.handle();
    let layout = LPARAM(language.layout.cast_signed());
    // SAFETY: the message carries an identifier, not a pointer; a stale handle makes the call fail.
    unsafe { PostMessageW(Some(target), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), layout) }?;
    Ok(())
}

fn describe(layout: HKL) -> InputLanguage {
    let layout = layout.0.expose_provenance();
    let language = u32::try_from(layout & LANGUAGE).unwrap_or(0);
    let mut buffer = [0_u16; NAME_CAPACITY];
    // SAFETY: the buffer outlives the call, which receives its length.
    unsafe { LCIDToLocaleName(language, Some(&mut buffer), 0) };
    let locale = HSTRING::from(text_until_zero(&buffer));
    InputLanguage {
        layout,
        code: locale_text(Some(&locale), LOCALE_SISO639LANGNAME).to_uppercase(),
        name: locale_text(Some(&locale), LOCALE_SLOCALIZEDDISPLAYNAME),
    }
}

/// Whether the user reads "3:05 PM" rather than "15:05".
#[must_use]
pub fn has_twelve_hour_clock() -> bool {
    !locale_text(None, LOCALE_SSHORTTIME).contains('H')
}

/// Without a locale, the choices of the user are read. An empty name would mean the neutral locale instead.
fn locale_text(locale: Option<&HSTRING>, kind: u32) -> String {
    let name = locale.map_or(PCWSTR::null(), |locale| PCWSTR(locale.as_ptr()));
    let mut buffer = [0_u16; 128];
    // SAFETY: the name is null or null-terminated; the buffer outlives the call, which receives its length.
    unsafe { GetLocaleInfoEx(name, kind, Some(&mut buffer)) };
    text_until_zero(&buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_installed_language_has_a_code_and_a_name() {
        let languages = installed();
        assert_ne!(languages, []);
        assert!(
            languages
                .iter()
                .all(|language| !language.code.is_empty() && !language.name.is_empty())
        );
    }
}
