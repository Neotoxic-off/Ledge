//! Fonts and text layout through `DirectWrite`.

use std::{cell::RefCell, collections::HashMap};

use windows::{
    Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_PARAGRAPH_ALIGNMENT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
        DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING,
        DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory,
        IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    },
    core::{PCWSTR, w},
};

use super::Color;
use crate::Result;

/// High enough for any text, low enough for `DirectWrite` arithmetic.
const UNLIMITED: f32 = 1.0e6;
const LOCALE: PCWSTR = w!("en-us");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

impl Align {
    const fn to_dwrite(self) -> DWRITE_TEXT_ALIGNMENT {
        match self {
            Self::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
            Self::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Self::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Text,
    /// Segoe Fluent Icons, the icon font that ships with Windows 11.
    Icon,
    Mono,
}

impl Font {
    const fn family(self) -> PCWSTR {
        match self {
            Self::Text => w!("Segoe UI Variable Text"),
            Self::Icon => w!("Segoe Fluent Icons"),
            Self::Mono => w!("Cascadia Mono"),
        }
    }
}

/// How text uses the height and the width of its area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Flow {
    /// One line, centred vertically, cut with an ellipsis.
    Line,
    /// Wrapped lines that start at the top.
    Paragraph,
}

impl Flow {
    const fn to_dwrite(self) -> (DWRITE_PARAGRAPH_ALIGNMENT, DWRITE_WORD_WRAPPING) {
        match self {
            Self::Line => (
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            Self::Paragraph => (DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_WORD_WRAPPING_WRAP),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Semibold,
}

impl Weight {
    const fn to_dwrite(self) -> DWRITE_FONT_WEIGHT {
        match self {
            Self::Regular => DWRITE_FONT_WEIGHT_REGULAR,
            Self::Semibold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
        }
    }
}

/// How to set a piece of text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub font: Font,
    pub size: f32,
    pub weight: Weight,
    pub align: Align,
    pub color: Color,
    pub flow: Flow,
}

/// Size of a laid out text, in device-independent pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextSize {
    pub width: f32,
    pub height: f32,
}

/// The parts of a style that need their own `DirectWrite` format.
#[derive(PartialEq, Eq, Hash)]
struct FormatKey {
    font: Font,
    size_bits: u32,
    weight: Weight,
    align: Align,
    flow: Flow,
}

impl From<&TextStyle> for FormatKey {
    fn from(style: &TextStyle) -> Self {
        Self {
            font: style.font,
            size_bits: style.size.to_bits(),
            weight: style.weight,
            align: style.align,
            flow: style.flow,
        }
    }
}

/// Lays out text and remembers the formats already created.
pub(super) struct TextEngine {
    factory: IDWriteFactory,
    formats: RefCell<HashMap<FormatKey, IDWriteTextFormat>>,
}

impl TextEngine {
    pub(super) fn new() -> Result<Self> {
        // SAFETY: the requested interface is the one the factory implements.
        let factory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }?;
        Ok(Self {
            factory,
            formats: RefCell::default(),
        })
    }

    pub(super) fn measure(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: f32,
    ) -> Result<TextSize> {
        let layout = self.layout(text, style, max_width.min(UNLIMITED), UNLIMITED)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: `metrics` outlives the call, which only writes to it.
        unsafe { layout.GetMetrics(&raw mut metrics) }?;
        Ok(TextSize {
            width: metrics.widthIncludingTrailingWhitespace,
            height: metrics.height,
        })
    }

    pub(super) fn layout(
        &self,
        text: &str,
        style: &TextStyle,
        width: f32,
        height: f32,
    ) -> Result<IDWriteTextLayout> {
        let format = self.format(style)?;
        let characters: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: `characters` outlives the call, which copies them.
        let layout = unsafe {
            self.factory
                .CreateTextLayout(&characters, &format, width.max(0.0), height.max(0.0))
        }?;
        Ok(layout)
    }

    pub(super) fn forget_formats(&self) {
        self.formats.borrow_mut().clear();
    }

    fn format(&self, style: &TextStyle) -> Result<IDWriteTextFormat> {
        let key = FormatKey::from(style);
        if let Some(format) = self.formats.borrow().get(&key) {
            return Ok(format.clone());
        }
        let format = self.create_format(style)?;
        self.formats.borrow_mut().insert(key, format.clone());
        Ok(format)
    }

    fn create_format(&self, style: &TextStyle) -> Result<IDWriteTextFormat> {
        // SAFETY: both strings are static and null-terminated.
        let format = unsafe {
            self.factory.CreateTextFormat(
                style.font.family(),
                None,
                style.weight.to_dwrite(),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                style.size,
                LOCALE,
            )
        }?;
        let (vertical, wrapping) = style.flow.to_dwrite();
        // SAFETY: `format` is live and used by this thread only, like in the calls below.
        unsafe { format.SetTextAlignment(style.align.to_dwrite()) }?;
        // SAFETY: see above.
        unsafe { format.SetParagraphAlignment(vertical) }?;
        // SAFETY: see above.
        unsafe { format.SetWordWrapping(wrapping) }?;
        self.trim_with_ellipsis(&format)?;
        Ok(format)
    }

    fn trim_with_ellipsis(&self, format: &IDWriteTextFormat) -> Result<()> {
        // SAFETY: `format` is live.
        let ellipsis = unsafe { self.factory.CreateEllipsisTrimmingSign(format) }?;
        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            ..Default::default()
        };
        // SAFETY: `trimming` outlives the call and `ellipsis` is live.
        Ok(unsafe { format.SetTrimming(&raw const trimming, &ellipsis) }?)
    }
}
