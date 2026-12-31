//! What the user asked Windows for, to see better or to have fewer animations.

use std::ffi::c_void;

use windows::{
    Win32::{
        Graphics::Gdi::{
            COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
            GetSysColor, SYS_COLOR_INDEX,
        },
        System::Registry::RRF_RT_REG_DWORD,
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{
                SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_ACTION,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
            },
        },
    },
    core::{BOOL, HSTRING, PCWSTR, w},
};

use crate::{Result, canvas::Color, interop::struct_size, registry};

const ACCESSIBILITY: PCWSTR = w!("Software\\Microsoft\\Accessibility");

/// The colours of the contrast theme chosen by the user.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContrastColors {
    pub background: Color,
    pub text: Color,
    pub disabled: Color,
    pub selection: Color,
    pub selected_text: Color,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EaseOfAccess {
    pub has_animations: bool,
    /// `None` without a contrast theme.
    pub contrast: Option<ContrastColors>,
    pub text_scale: TextScale,
}

/// How much larger than usual the user wants texts: Settings, Accessibility, Text size.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct TextScale(pub f32);

impl TextScale {
    pub const USUAL: Self = Self(1.0);

    /// How much a layout grows, when it bears no more than `most`. Nothing ever shrinks.
    #[must_use]
    pub const fn at_most(self, most: f32) -> f32 {
        self.0.min(most).max(Self::USUAL.0)
    }

    /// Windows offers 100 to 225 percent; anything else is a damaged value.
    fn from_percent(percent: u32) -> Self {
        u16::try_from(percent)
            .ok()
            .filter(|percent| (100..=225).contains(percent))
            .map_or(Self::USUAL, |percent| Self(f32::from(percent) / 100.0))
    }
}

/// Reads the settings as they are now.
///
/// # Errors
/// Fails when Windows refuses to give a setting.
pub fn read() -> Result<EaseOfAccess> {
    let mut has_animations = BOOL::default();
    // SAFETY: this setting is written as one BOOL.
    unsafe { read_setting(SPI_GETCLIENTAREAANIMATION, 0, &mut has_animations) }?;
    let size = struct_size::<HIGHCONTRASTW>();
    let mut contrast = HIGHCONTRASTW {
        cbSize: size,
        ..HIGHCONTRASTW::default()
    };
    // SAFETY: this setting is written as one HIGHCONTRASTW, whose size is announced.
    unsafe { read_setting(SPI_GETHIGHCONTRAST, size, &mut contrast) }?;
    Ok(EaseOfAccess {
        has_animations: has_animations.as_bool(),
        contrast: contrast
            .dwFlags
            .contains(HCF_HIGHCONTRASTON)
            .then(contrast_colors),
        text_scale: text_scale()?,
    })
}

/// Windows writes the value only once the user has moved the slider.
fn text_scale() -> Result<TextScale> {
    let name = HSTRING::from("TextScaleFactor");
    let value = registry::read(ACCESSIBILITY, &name, RRF_RT_REG_DWORD)?;
    let percent = value.and_then(|bytes| <[u8; 4]>::try_from(bytes).ok());
    Ok(percent.map_or(TextScale::USUAL, |bytes| {
        TextScale::from_percent(u32::from_ne_bytes(bytes))
    }))
}

/// # Safety
/// `T` must be the type that Windows documents for this setting.
unsafe fn read_setting<T>(
    action: SYSTEM_PARAMETERS_INFO_ACTION,
    size: u32,
    value: &mut T,
) -> Result<()> {
    let place: *mut c_void = (&raw mut *value).cast();
    let no_update = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    // SAFETY: `value` outlives the call; the caller vouches for its type.
    Ok(unsafe { SystemParametersInfoW(action, size, Some(place), no_update) }?)
}

fn contrast_colors() -> ContrastColors {
    ContrastColors {
        background: system_color(COLOR_WINDOW),
        text: system_color(COLOR_WINDOWTEXT),
        disabled: system_color(COLOR_GRAYTEXT),
        selection: system_color(COLOR_HIGHLIGHT),
        selected_text: system_color(COLOR_HIGHLIGHTTEXT),
    }
}

fn system_color(index: SYS_COLOR_INDEX) -> Color {
    // SAFETY: takes a constant and only reads.
    let [red, green, blue, _] = unsafe { GetSysColor(index) }.to_le_bytes();
    Color::from_rgb(red, green, blue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_can_be_read() {
        assert!(read().is_ok());
    }

    #[test]
    fn a_damaged_text_size_is_the_usual_one() {
        assert_eq!(TextScale::from_percent(150), TextScale(1.5));
        for damaged in [0, 99, 226, u32::MAX] {
            assert_eq!(TextScale::from_percent(damaged), TextScale::USUAL);
        }
    }

    #[test]
    fn a_layout_grows_within_its_room_and_never_shrinks() {
        let large = TextScale(2.0);
        let grown = [3.0, 1.5, 0.5].map(|most| TextScale(large.at_most(most)));
        assert_eq!(grown, [TextScale(2.0), TextScale(1.5), TextScale::USUAL]);
    }
}
