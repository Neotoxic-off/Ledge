//! Styles of the gallery: the shapes of a built-in style with other colours. They come from the network, so each one is
//! checked before it is used.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use super::{Style, StyleSpec};
use crate::accent::Accent;
use crate::color::{Contrast, Rgba};
use crate::settings::Opacity;
use crate::text::{CharLimit, sanitize};
use crate::tokens::{self, Dip};

const MAX_STYLES: usize = 40;
const MAX_NAME: CharLimit = CharLimit(24);
const MAX_RADIUS: u8 = 28;

/// A style that is safe to use: every text can be read on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Entry", into = "Entry")]
pub struct GalleryStyle(Entry);

/// What the file holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    name: String,
    /// Draws the controls, and says whether the style is dark or light.
    base: Style,
    body: HexColor,
    /// Without it the rows have no fill of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    row: Option<HexColor>,
    text: HexColor,
    text_secondary: HexColor,
    body_radius: u8,
    control_radius: u8,
}

/// An opaque colour, written `#RRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
struct HexColor(Rgba);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InvalidStyle {
    #[error("a colour is not written #RRGGBB")]
    Color,
    #[error("the style has no name")]
    Name,
    #[error("a corner is too round")]
    Radius,
    #[error("a text cannot be read on the style")]
    Unreadable,
}

impl GalleryStyle {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// The built-in style that draws the controls.
    #[must_use]
    pub const fn base(&self) -> Style {
        self.0.base
    }

    #[must_use]
    pub fn spec(&self) -> StyleSpec {
        self.0.spec()
    }
}

/// The styles of a gallery file. Those that this version cannot use are left out.
///
/// # Errors
/// Fails when the file is not a JSON list.
pub fn read_gallery(content: &[u8]) -> serde_json::Result<Vec<GalleryStyle>> {
    let entries: Vec<Value> = serde_json::from_slice(content)?;
    let styles = entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value(entry).ok());
    Ok(styles.take(MAX_STYLES).collect())
}

impl Entry {
    fn spec(&self) -> StyleSpec {
        StyleSpec {
            body: self.body.0,
            row: self.row.map(|color| color.0),
            text: self.text.0,
            text_secondary: self.text_secondary.0,
            body_radius: Dip(f32::from(self.body_radius)),
            control_radius: Dip(f32::from(self.control_radius)),
            ..self.base.spec()
        }
    }
}

impl TryFrom<Entry> for GalleryStyle {
    type Error = InvalidStyle;

    fn try_from(entry: Entry) -> Result<Self, InvalidStyle> {
        let name = sanitize(entry.name.trim(), MAX_NAME);
        if name.is_empty() {
            return Err(InvalidStyle::Name);
        }
        if entry.body_radius.max(entry.control_radius) > MAX_RADIUS {
            return Err(InvalidStyle::Radius);
        }
        if !is_readable(&entry.spec()) {
            return Err(InvalidStyle::Unreadable);
        }
        Ok(Self(Entry { name, ..entry }))
    }
}

impl From<GalleryStyle> for Entry {
    fn from(style: GalleryStyle) -> Self {
        style.0
    }
}

/// The same rules as for the built-in styles, whatever is behind the panel.
fn is_readable(spec: &StyleSpec) -> bool {
    let row = spec.row.unwrap_or(tokens::CONTROL);
    let through = |behind| Opacity::MIN.body_color(spec).over(behind);
    let grounds = [spec.body, row, through(Rgba::BLACK), through(Rgba::WHITE)];
    let accents = Accent::ALL.iter().map(|accent| accent.color(spec.scheme));
    let mut texts = accents.chain([spec.text, spec.text_secondary]);
    let states = [spec.states.danger, spec.states.ok, spec.states.warn];
    let can_read = |text: Rgba, ground: Rgba| text.contrast(ground) >= Contrast::READABLE;
    texts.all(|text| grounds.iter().all(|&ground| can_read(text, ground)))
        && states
            .iter()
            .all(|&state| can_read(state, spec.body) && can_read(state, row))
}

impl TryFrom<String> for HexColor {
    type Error = InvalidStyle;

    fn try_from(text: String) -> Result<Self, InvalidStyle> {
        let digits = text.strip_prefix('#').ok_or(InvalidStyle::Color)?;
        // The parser also accepts a sign.
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(InvalidStyle::Color);
        }
        let code = u32::from_str_radix(digits, 16).map_err(|_| InvalidStyle::Color)?;
        Ok(Self(Rgba::hex(code)))
    }
}

impl From<HexColor> for String {
    fn from(HexColor(color): HexColor) -> Self {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The file that users download.
    const PUBLISHED: &[u8] = include_bytes!("../../../../gallery/styles.json");

    fn entry() -> Value {
        json!({
            "name": "Basalt", "base": "strata", "body": "#14161A", "row": "#1F2329",
            "text": "#F2F4F6", "text_secondary": "#BCC2CA", "body_radius": 10, "control_radius": 6,
        })
    }

    #[test]
    fn every_published_style_can_be_used() -> serde_json::Result<()> {
        let entries: Vec<Value> = serde_json::from_slice(PUBLISHED)?;
        assert_eq!(read_gallery(PUBLISHED)?.len(), entries.len());
        Ok(())
    }

    #[test]
    fn a_style_survives_the_settings() -> serde_json::Result<()> {
        let style: GalleryStyle = serde_json::from_value(entry())?;
        assert_eq!(serde_json::to_value(&style)?, entry());
        assert_eq!(style.spec().body, Rgba::rgb(0x14, 0x16, 0x1A));
        Ok(())
    }

    #[test]
    fn styles_that_cannot_be_used_are_left_out() -> serde_json::Result<()> {
        let mut entries = vec![entry()];
        for (field, value) in [
            ("text", json!("#14161A")),
            ("body", json!("#+4161A")),
            ("body", json!("red")),
            ("name", json!(" ")),
            ("base", json!("later")),
            ("body_radius", json!(200)),
        ] {
            let mut wrong = entry();
            wrong[field] = value;
            entries.push(wrong);
        }
        let content = serde_json::to_vec(&entries)?;
        assert_eq!(read_gallery(&content)?.len(), 1);
        assert!(read_gallery(b"{}").is_err());
        Ok(())
    }
}
