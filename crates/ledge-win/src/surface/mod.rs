//! A borderless window drawn through `DirectComposition`.

mod input;

use std::rc::Rc;

use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        Graphics::{
            Direct2D::ID2D1DeviceContext,
            DirectComposition::{
                DCompositionCreateDevice2, IDCompositionDesktopDevice, IDCompositionRectangleClip,
                IDCompositionSurface, IDCompositionTarget, IDCompositionVisual2,
            },
            Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_TOPMOST, SW_HIDE, SW_SHOWNOACTIVATE,
            SWP_NOACTIVATE, SWP_NOOWNERZORDER, SetForegroundWindow, SetWindowPos, ShowWindow,
            WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        },
    },
    core::HSTRING,
};

use crate::{
    Result,
    canvas::{Canvas, Painter, Rect, TextSize, TextStyle},
};

pub use input::{Button, Input, SurfaceId};
use input::{WINDOW_CLASS, register_class};

/// Screen rectangle in real pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Creates surfaces that share one painter.
pub struct Compositor {
    painter: Rc<Painter>,
    device: IDCompositionDesktopDevice,
}

impl Compositor {
    /// # Errors
    /// Fails when Windows cannot create the composition device or the window class.
    pub fn new(painter: Rc<Painter>) -> Result<Self> {
        // SAFETY: the painter's Direct2D device is live.
        let device = unsafe { DCompositionCreateDevice2(&painter.d2d) }?;
        register_class()?;
        Ok(Self { painter, device })
    }

    /// Creates a hidden surface. `title` is what screen readers announce.
    ///
    /// # Errors
    /// Fails when Windows cannot create the window.
    pub fn surface(&self, title: &str, bounds: Bounds, scale: f32) -> Result<Surface> {
        // SAFETY: a null name returns this executable's module.
        let module = unsafe { GetModuleHandleW(None) }?;
        let title = HSTRING::from(title);
        // SAFETY: the class is registered and the title outlives the call.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                WINDOW_CLASS,
                &title,
                WS_POPUP,
                bounds.x,
                bounds.y,
                i32::try_from(bounds.width).unwrap_or(i32::MAX),
                i32::try_from(bounds.height).unwrap_or(i32::MAX),
                None,
                None,
                Some(module.into()),
                None,
            )
        }?;
        let window = OwnedWindow(window);
        // SAFETY: `window` is live and has no other composition target.
        let target = unsafe { self.device.CreateTargetForHwnd(window.0, true) }?;
        // SAFETY: the device is live.
        let visual = unsafe { self.device.CreateVisual() }?;
        // SAFETY: the visual comes from the same device as the target.
        unsafe { target.SetRoot(&visual) }?;
        // SAFETY: the device is live.
        let clip = unsafe { self.device.CreateRectangleClip() }?;
        Ok(Surface {
            painter: Rc::clone(&self.painter),
            device: self.device.clone(),
            _target: target,
            visual,
            clip: RoundedClip(clip),
            content: None,
            window,
            bounds,
            scale,
        })
    }

    /// Shows every pending change on the next frame.
    ///
    /// # Errors
    /// Fails when the composition device is lost.
    pub fn commit(&self) -> Result<()> {
        // SAFETY: the device is live.
        Ok(unsafe { self.device.Commit() }?)
    }
}

/// The visible part of a surface, with rounded corners.
struct RoundedClip(IDCompositionRectangleClip);

impl RoundedClip {
    fn set(&self, area: Rect, radius: f32, scale: f32) -> Result<()> {
        let clip = &self.0;
        let radius = radius * scale;
        // SAFETY: the clip is live.
        unsafe { clip.SetLeft2(area.x * scale) }?;
        // SAFETY: the clip is live.
        unsafe { clip.SetTop2(area.y * scale) }?;
        // SAFETY: the clip is live.
        unsafe { clip.SetRight2(area.right() * scale) }?;
        // SAFETY: the clip is live.
        unsafe { clip.SetBottom2(area.bottom() * scale) }?;
        // SAFETY: the clip is live.
        unsafe { clip.SetTopLeftRadiusX2(radius) }?;
        // SAFETY: the clip is live.
        unsafe { clip.SetTopLeftRadiusY2(radius) }?;
        // SAFETY: the clip is live.
        unsafe { clip.SetTopRightRadiusX2(radius) }?;
        // SAFETY: the clip is live.
        unsafe { clip.SetTopRightRadiusY2(radius) }?;
        // SAFETY: the clip is live.
        unsafe { clip.SetBottomLeftRadiusX2(radius) }?;
        // SAFETY: the clip is live.
        unsafe { clip.SetBottomLeftRadiusY2(radius) }?;
        // SAFETY: the clip is live.
        unsafe { clip.SetBottomRightRadiusX2(radius) }?;
        // SAFETY: the clip is live.
        unsafe { clip.SetBottomRightRadiusY2(radius) }?;
        Ok(())
    }
}

struct OwnedWindow(HWND);

impl Drop for OwnedWindow {
    fn drop(&mut self) {
        // SAFETY: the window was created on this thread (it is not Send) and dies only here.
        let _destroyed = unsafe { DestroyWindow(self.0) };
    }
}

/// A window of the bar. Changes appear after [`Compositor::commit`].
pub struct Surface {
    painter: Rc<Painter>,
    device: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    visual: IDCompositionVisual2,
    clip: RoundedClip,
    content: Option<(IDCompositionSurface, u32, u32)>,
    window: OwnedWindow,
    bounds: Bounds,
    scale: f32,
}

impl Surface {
    #[must_use]
    pub fn id(&self) -> SurfaceId {
        SurfaceId(self.window.0.0 as isize)
    }

    #[must_use]
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    #[must_use]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Size of `text` when limited to `max_width`.
    ///
    /// # Errors
    /// Fails when the font cannot be loaded.
    pub fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> Result<TextSize> {
        self.painter.measure(text, style, max_width)
    }

    /// Redraws the whole surface.
    ///
    /// # Errors
    /// Fails when the drawing or the composition device fails.
    pub fn draw(&mut self, draw: impl FnOnce(&Canvas) -> Result<()>) -> Result<()> {
        let (width, height) = (self.bounds.width.max(1), self.bounds.height.max(1));
        let content = match &self.content {
            Some((content, w, h)) if (*w, *h) == (width, height) => content.clone(),
            _ => self.allocate(width, height)?,
        };
        let mut offset = POINT::default();
        // SAFETY: `offset` outlives the call; a null rectangle means the whole surface.
        let drawing: ID2D1DeviceContext = unsafe { content.BeginDraw(None, &raw mut offset) }?;
        let drawn = Canvas::new(&self.painter, drawing, self.scale, (offset.x, offset.y))
            .and_then(|canvas| draw(&canvas));
        // SAFETY: matches the BeginDraw above, whatever the drawing returned.
        unsafe { content.EndDraw() }?;
        drawn
    }

    /// Frees the pixels. The next [`Surface::draw`] allocates them again.
    ///
    /// # Errors
    /// Fails when the composition device is lost.
    pub fn release_pixels(&mut self) -> Result<()> {
        self.content = None;
        // SAFETY: a null content is allowed and detaches the surface.
        Ok(unsafe { self.visual.SetContent(None) }?)
    }

    /// Shows only `area`, with rounded corners. Used to open and close panels.
    ///
    /// # Errors
    /// Fails when the composition device is lost.
    pub fn set_clip(&self, area: Rect, radius: f32) -> Result<()> {
        self.clip.set(area, radius, self.scale)?;
        // SAFETY: the clip and the visual come from the same device.
        Ok(unsafe { self.visual.SetClip(&self.clip.0) }?)
    }

    /// Moves or resizes the window. A new size needs a new [`Surface::draw`].
    ///
    /// # Errors
    /// Fails when Windows refuses the position.
    pub fn place(&mut self, bounds: Bounds, scale: f32) -> Result<()> {
        // SAFETY: the window is live and owned by this thread.
        unsafe {
            SetWindowPos(
                self.window.0,
                Some(HWND_TOPMOST),
                bounds.x,
                bounds.y,
                i32::try_from(bounds.width).unwrap_or(i32::MAX),
                i32::try_from(bounds.height).unwrap_or(i32::MAX),
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
        }?;
        self.bounds = bounds;
        self.scale = scale;
        Ok(())
    }

    pub fn set_visible(&self, visible: bool) {
        let command = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
        // SAFETY: the window is live and owned by this thread.
        let _was_visible = unsafe { ShowWindow(self.window.0, command) };
    }

    /// Takes the keyboard, for panels with text fields and shortcuts.
    #[must_use]
    pub fn focus(&self) -> bool {
        // SAFETY: the window is live and owned by this thread.
        unsafe { SetForegroundWindow(self.window.0) }.as_bool()
    }

    fn allocate(&mut self, width: u32, height: u32) -> Result<IDCompositionSurface> {
        // SAFETY: the device is live and the size is at least one pixel.
        let content = unsafe {
            self.device.CreateSurface(
                width,
                height,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_ALPHA_MODE_PREMULTIPLIED,
            )
        }?;
        // SAFETY: the surface comes from the same device as the visual.
        unsafe { self.visual.SetContent(&content) }?;
        self.content = Some((content.clone(), width, height));
        Ok(content)
    }
}
