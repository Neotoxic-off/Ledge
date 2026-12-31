//! The light or dark colours of Windows and of the apps that follow it.

use windows::{
    Win32::{
        Foundation::{LPARAM, WPARAM},
        System::Registry::RRF_RT_REG_DWORD,
        UI::WindowsAndMessaging::{HWND_BROADCAST, SendNotifyMessageW, WM_SETTINGCHANGE},
    },
    core::{HSTRING, PCWSTR, h, w},
};

use crate::{Result, registry};

const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
/// What Windows calls a change of colours.
const CHANGE: PCWSTR = w!("ImmersiveColorSet");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorTheme {
    Light,
    Dark,
}

impl ColorTheme {
    /// The theme of the apps.
    ///
    /// # Errors
    /// Fails when the registry cannot be read.
    pub fn current() -> Result<Self> {
        let value = registry::read(KEY, h!("AppsUseLightTheme"), RRF_RT_REG_DWORD)?;
        // Windows is light until the user chooses.
        let is_dark = value.is_some_and(|bytes| bytes.iter().all(|&byte| byte == 0));
        Ok(if is_dark { Self::Dark } else { Self::Light })
    }

    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }

    /// Gives this theme to Windows and to the apps.
    ///
    /// # Errors
    /// Fails when the registry cannot be written.
    pub fn apply(self) -> Result<()> {
        let is_light = u32::from(self == Self::Light);
        let names: [&HSTRING; 2] = [h!("AppsUseLightTheme"), h!("SystemUsesLightTheme")];
        for name in names {
            registry::write_number(KEY, name, is_light)?;
        }
        let change = LPARAM(CHANGE.as_ptr().expose_provenance().cast_signed());
        // SAFETY: the text is static, so it is still there when the windows read it.
        unsafe { SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), change) }?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_of_this_pc_can_be_read_and_has_an_opposite() -> Result<()> {
        let theme = ColorTheme::current()?;
        assert_ne!(theme, theme.other());
        assert_eq!(theme, theme.other().other());
        Ok(())
    }
}
