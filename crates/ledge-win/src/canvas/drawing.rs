//! The drawing operations available to a view.

use std::cell::RefCell;

use windows::Win32::Graphics::Direct2D::{
    Common::{D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP},
    ID2D1GeometrySink, ID2D1PathGeometry,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BUFFER_PRECISION_8BPC_UNORM,
    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED, D2D1_COLOR_SPACE_SRGB,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_EXTEND_MODE_CLAMP,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    ID2D1DeviceContext, ID2D1LinearGradientBrush, ID2D1SolidColorBrush,
};
use windows_numerics::{Matrix3x2, Vector2};

use super::{
    Color, Heard, Image, Painter, Rect,
    geometry::to_f32,
    painter::BASE_DPI,
    text::{TextSize, TextStyle},
    text_map::TextMap,
};
use crate::{Result, apps::Icon};

/// Farther than any drawing goes.
const FAR: f32 = 100_000.0;

/// One drawing pass. Coordinates are device-independent pixels.
pub struct Canvas<'painter> {
    painter: &'painter Painter,
    pub(super) context: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    /// `None` while nobody reads the surface.
    pub(super) heard: Option<RefCell<Heard>>,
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
            heard: None,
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

    /// Fills `area` with colours that change from its top to its bottom. The stops go from 0 to 1.
    ///
    /// # Errors
    /// Fails when the drawing device is lost.
    pub fn shade(&self, area: Rect, radius: f32, stops: &[(f32, Color)]) -> Result<()> {
        let brush = self.falling(area, stops)?;
        let shape = rounded(area, radius);
        // SAFETY: `shape` and `brush` outlive the call and the context is drawing.
        unsafe {
            self.context.FillRoundedRectangle(&raw const shape, &brush);
        };
        Ok(())
    }

    /// Outlines `area` like [`Canvas::stroke`], with the colours of [`Canvas::shade`].
    ///
    /// # Errors
    /// Fails when the drawing device is lost.
    pub fn shaded_stroke(
        &self,
        area: Rect,
        radius: f32,
        width: f32,
        stops: &[(f32, Color)],
    ) -> Result<()> {
        let brush = self.falling(area, stops)?;
        let shape = rounded(area.inset(width / 2.0), (radius - width / 2.0).max(0.0));
        // SAFETY: `shape` and `brush` outlive the call and the context is drawing.
        unsafe {
            self.context
                .DrawRoundedRectangle(&raw const shape, &brush, width, None);
        };
        Ok(())
    }

    pub(super) fn falling(
        &self,
        area: Rect,
        stops: &[(f32, Color)],
    ) -> Result<ID2D1LinearGradientBrush> {
        let stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|&(position, color)| D2D1_GRADIENT_STOP {
                position,
                color: color.to_d2d(),
            })
            .collect();
        // SAFETY: the stops outlive the call, which copies them.
        let stops = unsafe {
            self.context.CreateGradientStopCollection(
                &stops,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_BUFFER_PRECISION_8BPC_UNORM,
                D2D1_EXTEND_MODE_CLAMP,
                D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
            )
        }?;
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 {
                x: area.x,
                y: area.y,
            },
            endPoint: Vector2 {
                x: area.x,
                y: area.bottom(),
            },
        };
        // SAFETY: `line` outlives the call, which copies it.
        Ok(unsafe {
            self.context
                .CreateLinearGradientBrush(&raw const line, None, &stops)
        }?)
    }

    /// Makes an area transparent again, so that what lies under the surface shows through.
    pub fn erase(&self, area: Rect) {
        self.clipped(area, |canvas| {
            // SAFETY: the context is drawing; a null colour clears to transparent black.
            unsafe { canvas.context.Clear(None) };
        });
    }

    /// Makes an image ready to draw.
    ///
    /// # Errors
    /// Fails when Direct2D cannot store the image.
    pub fn load(&self, icon: &Icon) -> Result<Image> {
        self.painter.image(&icon.pixels, icon.width, icon.height)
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

    /// Fills the shape made by joining the corners in order.
    ///
    /// # Errors
    /// Fails when Direct2D cannot build the shape.
    pub fn polygon(&self, corners: &[(f32, f32)], color: Color) -> Result<()> {
        let shape = self.shape(|sink| trace_polygon(sink, corners))?;
        let brush = self.ink(color);
        // SAFETY: the shape is closed and the context is drawing.
        unsafe { self.context.FillGeometry(&shape, brush, None) };
        Ok(())
    }

    /// Draws the outline of a shape, half inside and half outside.
    ///
    /// # Errors
    /// Fails when Direct2D cannot build the shape.
    pub fn polygon_outline(&self, corners: &[(f32, f32)], width: f32, color: Color) -> Result<()> {
        let shape = self.shape(|sink| trace_polygon(sink, corners))?;
        let brush = self.ink(color);
        // SAFETY: the shape is closed and the context is drawing.
        unsafe { self.context.DrawGeometry(&shape, brush, width, None) };
        Ok(())
    }

    pub(super) fn shape(
        &self,
        trace: impl FnOnce(&ID2D1GeometrySink),
    ) -> Result<ID2D1PathGeometry> {
        // SAFETY: the context is live.
        let factory = unsafe { self.context.GetFactory() }?;
        // SAFETY: the factory is live.
        let shape = unsafe { factory.CreatePathGeometry() }?;
        // SAFETY: the shape is new, so its only sink is this one.
        let sink = unsafe { shape.Open() }?;
        trace(&sink);
        // SAFETY: `trace` leaves no open figure.
        unsafe { sink.Close() }?;
        Ok(shape)
    }

    /// # Errors
    /// Fails when the font cannot be loaded.
    pub fn text(&self, text: &str, area: Rect, style: &TextStyle) -> Result<()> {
        self.hear(text, area, style.font);
        self.draw_map(&self.text_map(text, area, style)?, style.color);
        Ok(())
    }

    /// Lays a text out without drawing it, to find where its characters are.
    ///
    /// # Errors
    /// Fails when the font cannot be loaded.
    pub fn text_map<'text>(
        &self,
        text: &'text str,
        area: Rect,
        style: &TextStyle,
    ) -> Result<TextMap<'text>> {
        let layout = self
            .painter
            .text
            .layout(text, style, area.width, area.height)?;
        Ok(TextMap::new(text, layout, (area.x, area.y)))
    }

    pub fn draw_map(&self, map: &TextMap<'_>, color: Color) {
        let brush = self.ink(color);
        // SAFETY: the context is drawing; the layout and the brush are live.
        unsafe {
            self.context.DrawTextLayout(
                Vector2::new(map.origin.0, map.origin.1),
                &map.layout,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        };
    }

    /// Prepares BGRA pixels with premultiplied alpha, to draw them here and in later drawings.
    ///
    /// # Errors
    /// Fails when the size does not match the pixels.
    pub fn load_image(&self, pixels: &[u8], width: u32, height: u32) -> Result<Image> {
        self.painter.image(pixels, width, height)
    }

    pub fn image(&self, image: &Image, area: Rect, opacity: f32) {
        let area = area.to_d2d();
        // SAFETY: `area` outlives the call and the bitmap belongs to the same device.
        unsafe {
            self.context.DrawBitmap(
                &image.0,
                Some(&raw const area),
                opacity,
                // An icon is drawn smaller than its pixels: without this it looks jagged.
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
        };
    }

    /// Draws an image that fills `area`, with its corners cut.
    ///
    /// # Errors
    /// Fails when the drawing device is lost.
    pub fn rounded_image(&self, image: &Image, area: Rect, radius: f32) -> Result<()> {
        // SAFETY: the bitmap is live.
        let size = unsafe { image.0.GetSize() };
        let (width, height) = (area.width / size.width, area.height / size.height);
        let placed = Matrix3x2::scale(width, height) * Matrix3x2::translation(area.x, area.y);
        // SAFETY: the bitmap belongs to the same device as the context.
        let brush = unsafe { self.context.CreateBitmapBrush(&image.0, None, None) }?;
        // SAFETY: `placed` outlives the call.
        unsafe { brush.SetTransform(&raw const placed) };
        let shape = rounded(area, radius);
        // SAFETY: `shape` outlives the call and the context is drawing.
        unsafe {
            self.context.FillRoundedRectangle(&raw const shape, &brush);
        };
        Ok(())
    }

    /// Draws with the origin moved by `x` and `y`.
    pub fn shifted<T>(&self, x: f32, y: f32, draw: impl FnOnce(&Self) -> T) -> T {
        self.transformed(Matrix3x2::translation(x, y), draw)
    }

    fn transformed<T>(&self, change: Matrix3x2, draw: impl FnOnce(&Self) -> T) -> T {
        let mut previous = Matrix3x2::default();
        // SAFETY: `previous` outlives the call, which only writes to it.
        unsafe { self.context.GetTransform(&raw mut previous) };
        let moved = change * previous;
        // SAFETY: `moved` outlives the call.
        unsafe { self.context.SetTransform(&raw const moved) };
        let result = draw(self);
        // SAFETY: `previous` outlives the call.
        unsafe { self.context.SetTransform(&raw const previous) };
        result
    }

    /// Draws as one picture that lets what is under it show: 0 is invisible, 1 solid.
    pub fn faded<T>(&self, opacity: f32, draw: impl FnOnce(&Self) -> T) -> T {
        if opacity >= 1.0 {
            return draw(self);
        }
        let layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: Rect::new(-FAR, -FAR, 2.0 * FAR, 2.0 * FAR).to_d2d(),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: opacity.max(0.0),
            ..Default::default()
        };
        // SAFETY: `layer` outlives the call and holds no mask; the matching pop is just below.
        unsafe { self.context.PushLayer(&raw const layer, None) };
        let result = draw(self);
        // SAFETY: matches the push above.
        unsafe { self.context.PopLayer() };
        result
    }

    /// Draws with everything outside `visible` cut off.
    pub fn clipped<T>(&self, visible: Rect, draw: impl FnOnce(&Self) -> T) -> T {
        let first = self.heard_count();
        let area = visible.to_d2d();
        // SAFETY: `area` outlives the call; the matching pop is just below.
        unsafe {
            self.context
                .PushAxisAlignedClip(&raw const area, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        };
        let result = draw(self);
        // SAFETY: matches the push above.
        unsafe { self.context.PopAxisAlignedClip() };
        self.clip_heard(first, visible);
        result
    }

    /// # Errors
    /// Fails when the font cannot be loaded.
    pub fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> Result<TextSize> {
        self.painter.measure(text, style, max_width)
    }

    pub(super) fn ink(&self, color: Color) -> &ID2D1SolidColorBrush {
        let color = color.to_d2d();
        // SAFETY: `color` outlives the call, which copies it.
        unsafe { self.brush.SetColor(&raw const color) };
        &self.brush
    }
}

/// Without corners the shape stays empty.
fn trace_polygon(sink: &ID2D1GeometrySink, corners: &[(f32, f32)]) {
    let Some((first, others)) = corners.split_first() else {
        return;
    };
    // SAFETY: the sink is open and has no figure yet.
    unsafe { sink.BeginFigure(Vector2::new(first.0, first.1), D2D1_FIGURE_BEGIN_FILLED) };
    for corner in others {
        // SAFETY: a figure is started.
        unsafe { sink.AddLine(Vector2::new(corner.0, corner.1)) };
    }
    // SAFETY: a figure is started.
    unsafe { sink.EndFigure(D2D1_FIGURE_END_CLOSED) };
}

fn rounded(area: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius.min(area.width / 2.0).min(area.height / 2.0);
    D2D1_ROUNDED_RECT {
        rect: area.to_d2d(),
        radiusX: radius,
        radiusY: radius,
    }
}
