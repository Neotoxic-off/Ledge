//! Colours and text sizes of the design.

use ledge_core::{
    accent::Accent,
    color::Rgba,
    settings::{Look, Panel},
    style::{Scheme, Style},
    tokens,
};
use ledge_win::{
    Result,
    canvas::{Align, Canvas, Color, Flow, Font, Rect, TextStyle, Weight},
    ease_of_access::ContrastColors,
};

/// The light that falls on the edge of a sheet of glass, from its top to its bottom.
const GLASS_RIM: [(f32, f32); 3] = [(0.0, 0.34), (0.4, 0.1), (1.0, 0.05)];
/// The light on the top of the sheet itself, which fades over this height.
const GLASS_SHEEN: f32 = 0.05;
const SHEEN_HEIGHT: f32 = 48.0;
const RIM_WIDTH: f32 = 1.0;

/// Colours and shapes of a style, ready to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub style: Style,
    pub background: Color,
    pub border: Color,
    pub raised: Color,
    pub text: Color,
    /// The outline of a control that has no fill.
    pub edge: Color,
    /// The part of a line that is still empty.
    pub track: Color,
    pub muted: Color,
    /// For units and secondary marks only.
    pub faint: Color,
    pub accent: Color,
    /// Text drawn on top of the accent colour.
    pub on_accent: Color,
    pub danger: Color,
    /// Something waits for the user.
    pub warn: Color,
    pub body_radius: f32,
    pub control_radius: f32,
}

impl Theme {
    /// The colours of a panel, or of the bar when there is none.
    pub fn new(look: &Look, panel: Option<Panel>) -> Self {
        let (style, spec) = look.spec(panel);
        let border = match spec.scheme {
            Scheme::Dark => tokens::OUTER_EDGE,
            Scheme::Light => spec.edge(),
        };
        Self {
            style,
            background: color(look.panel_opacity.body_color(&spec)),
            border: color(border),
            raised: color(spec.control()),
            text: color(spec.text),
            edge: color(spec.edge()),
            track: color(spec.track()),
            muted: color(spec.text_secondary),
            faint: color(spec.text_faint()),
            accent: color(look.accent.color(spec.scheme)),
            on_accent: color(Accent::ink(spec.scheme)),
            danger: color(spec.states.danger),
            warn: color(spec.states.warn),
            body_radius: spec.body_radius.0,
            control_radius: spec.control_radius.0,
        }
    }

    /// The part of an area to blur behind this body: none when nothing shows through it.
    pub fn glass(&self, area: Rect) -> Rect {
        if self.background.alpha < 1.0 {
            area
        } else {
            Rect::new(area.x, area.y, 0.0, 0.0)
        }
    }

    /// Draws the sheet that a pill or a panel is made of.
    pub fn draw_ground(&self, canvas: &Canvas, area: Rect, radius: f32) -> Result<()> {
        canvas.fill(area, radius, self.background);
        if self.style != Style::Glass || self.background.alpha >= 1.0 {
            canvas.stroke(area, radius, RIM_WIDTH, self.border);
            return Ok(());
        }
        let light = |alpha| Color::WHITE.with_alpha(alpha);
        let end = (SHEEN_HEIGHT / area.height.max(1.0)).min(1.0);
        let sheen = [(0.0, light(GLASS_SHEEN)), (end, light(0.0))];
        canvas.shade(area, radius, &sheen)?;
        let rim = GLASS_RIM.map(|(place, alpha)| (place, light(alpha)));
        canvas.shaded_stroke(area, radius, RIM_WIDTH, &rim)
    }

    /// Keeps the shapes of the style, with the colours of a contrast theme when there is one.
    pub fn with_contrast(self, contrast: Option<ContrastColors>) -> Self {
        let Some(colors) = contrast else {
            return self;
        };
        Self {
            background: colors.background,
            border: colors.text,
            raised: colors.background,
            text: colors.text,
            edge: colors.text,
            track: colors.disabled,
            muted: colors.text,
            faint: colors.disabled,
            accent: colors.selection,
            on_accent: colors.selected_text,
            danger: colors.text,
            warn: colors.text,
            ..self
        }
    }
}

pub fn color(value: Rgba) -> Color {
    Color::from_rgb(value.r, value.g, value.b).with_alpha(f32::from(value.a) / 255.0)
}

/// The text sizes of the design, in device-independent pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRole {
    Title,
    /// Text of the bar and of labels.
    Label,
    Strong,
    /// Text to read or to write.
    Body,
    BodyStrong,
    Heading,
    /// A number that the panel is about.
    Figure,
    LargeFigure,
    Caption,
    Icon,
}

impl TextRole {
    /// The style of one line of text.
    pub const fn style(self, color: Color, align: Align) -> TextStyle {
        let (font, size, weight) = match self {
            Self::Title => (Font::Text, 20.0, Weight::Semibold),
            Self::Label => (Font::Text, 13.0, Weight::Regular),
            Self::Strong => (Font::Text, 13.0, Weight::Semibold),
            Self::Body => (Font::Text, 14.0, Weight::Regular),
            Self::BodyStrong => (Font::Text, 14.0, Weight::Semibold),
            Self::Heading => (Font::Text, 17.0, Weight::Semibold),
            Self::Figure => (Font::Text, 32.0, Weight::Semibold),
            Self::LargeFigure => (Font::Text, 56.0, Weight::Semibold),
            Self::Caption => (Font::Text, 12.0, Weight::Regular),
            Self::Icon => (Font::Icon, 16.0, Weight::Regular),
        };
        TextStyle {
            font,
            size,
            weight,
            align,
            color,
            flow: Flow::Line,
        }
    }
}

/// Lightens a control while the pointer is over it. A strength of 1 is the usual one.
pub fn draw_hover(canvas: &Canvas, theme: Theme, area: Rect, (radius, strength): (f32, f32)) {
    let alpha = strength * f32::from(tokens::HOVER_ALPHA) / 255.0;
    canvas.fill(area, radius, theme.text.with_alpha(alpha));
}

/// Draws one glyph of the icon font in the middle of an area.
pub fn draw_icon(canvas: &Canvas, glyph: char, area: Rect, color: Color) -> Result<()> {
    let style = TextRole::Icon.style(color, Align::Center);
    canvas.text(glyph.encode_utf8(&mut [0; 4]), area, &style)
}
