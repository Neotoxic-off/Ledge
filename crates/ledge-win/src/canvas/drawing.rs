//! The drawing operations available to a view.

use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1DeviceContext, ID2D1SolidColorBrush,
};
use windows_numerics::{Matrix3x2, Vector2};

use super::{
    Color, Image, Painter, Rect,
    geometry::to_f32,
    painter::BASE_DPI,
    text::{TextSize, TextStyle},
};
use crate::Result;

/// One drawing pass. Coordinates are device-independent pixels.
pub struct Canvas<'painter> {
    painter: &'painter Painter,
    context: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
}

impl<'painter> Canvas<'painter> {
    /// `offset` is where Windows wants the drawing to start, in real pixels.
    pub(crate) fn new(
        painter: &'painter Painter,
        context: ID2D1DeviceContext,
        scale: f32,
        offset: (i32, i32),
    ) -> Result<Self> {
        // SAFETY: the context is live and drawing.
        unsafe { context.SetDpi(BASE_DPI * scale, BASE_DPI * scale) };
        let origin = Matrix3x2::translation(to_f32(offset.0) / scale, to_f32(offset.1) / scale);
        // SAFETY: `origin` outlives the call.
        unsafe { context.SetTransform(&raw const origin) };
        // SAFETY: greyscale is the only text smoothing allowed on a transparent target.
        unsafe { context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE) };
        let white = Color::WHITE.to_d2d();
        // SAFETY: `white` outlives the call.
        let brush = unsafe { context.CreateSolidColorBrush(&raw const white, None) }?;
        // SAFETY: a null colour clears to transparent black.
        unsafe { context.Clear(None) };
        Ok(Self {
            painter,
            context,
            brush,
        })
    }

    pub fn fill(&self, area: Rect, radius: f32, color: Color) {
        let shape = rounded(area, radius);
        // SAFETY: `shape` outlives the call and the context is drawing.
        unsafe {
            self.context
                .FillRoundedRectangle(&raw const shape, self.ink(color));
        };
    }

    /// Outlines `area`, keeping the stroke inside it.
    pub fn stroke(&self, area: Rect, radius: f32, width: f32, color: Color) {
        let shape = rounded(area.inset(width / 2.0), (radius - width / 2.0).max(0.0));
        let brush = self.ink(color);
        // SAFETY: `shape` outlives the call and the context is drawing.
        unsafe {
            self.context
                .DrawRoundedRectangle(&raw const shape, brush, width, None);
        };
    }

    pub fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, color: Color) {
        let brush = self.ink(color);
        // SAFETY: the context is drawing and the brush is live.
        unsafe {
            self.context.DrawLine(
                Vector2::new(from.0, from.1),
                Vector2::new(to.0, to.1),
                brush,
                width,
                None,
            );
        };
    }

    /// # Errors
    /// Fails when the font cannot be loaded.
    pub fn text(&self, text: &str, area: Rect, style: &TextStyle) -> Result<()> {
        let layout = self
            .painter
            .text
            .layout(text, style, area.width, area.height)?;
        let brush = self.ink(style.color);
        // SAFETY: the context is drawing; the layout and the brush are live.
        unsafe {
            self.context.DrawTextLayout(
                Vector2::new(area.x, area.y),
                &layout,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        };
        Ok(())
    }

    pub fn image(&self, image: &Image, area: Rect, opacity: f32) {
        let area = area.to_d2d();
        // SAFETY: `area` outlives the call and the bitmap belongs to the same device.
        unsafe {
            self.context.DrawBitmap(
                &image.0,
                Some(&raw const area),
                opacity,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        };
    }

    /// Draws with everything outside `area` cut off.
    pub fn clipped<T>(&self, area: Rect, draw: impl FnOnce(&Self) -> T) -> T {
        let area = area.to_d2d();
        // SAFETY: `area` outlives the call; the matching pop is just below.
        unsafe {
            self.context
                .PushAxisAlignedClip(&raw const area, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        };
        let result = draw(self);
        // SAFETY: matches the push above.
        unsafe { self.context.PopAxisAlignedClip() };
        result
    }

    /// # Errors
    /// Fails when the font cannot be loaded.
    pub fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> Result<TextSize> {
        self.painter.measure(text, style, max_width)
    }

    fn ink(&self, color: Color) -> &ID2D1SolidColorBrush {
        let color = color.to_d2d();
        // SAFETY: `color` outlives the call, which copies it.
        unsafe { self.brush.SetColor(&raw const color) };
        &self.brush
    }
}

fn rounded(area: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius.min(area.width / 2.0).min(area.height / 2.0);
    D2D1_ROUNDED_RECT {
        rect: area.to_d2d(),
        radiusX: radius,
        radiusY: radius,
    }
}
