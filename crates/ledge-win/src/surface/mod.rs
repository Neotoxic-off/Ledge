//! A borderless window drawn through `DirectComposition`.

mod file_drag;
mod glass;
mod input;
mod keys;

use std::rc::Rc;

use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        Graphics::{
            Direct2D::ID2D1DeviceContext,
            DirectComposition::{
                DCompositionCreateDevice2, DCompositionWaitForCompositorClock,
                IDCompositionDesktopDevice, IDCompositionRectangleClip, IDCompositionSurface,
                IDCompositionTarget, IDCompositionVisual, IDCompositionVisual3,
            },
            Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetCursorPos, HWND_TOPMOST, SET_WINDOW_POS_FLAGS,
            SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
            SWP_NOZORDER, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WS_EX_LAYERED,
            WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
            WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
    core::{HSTRING, Interface},
};
use windows_numerics::Matrix3x2;

use crate::{
    Result,
    automation::{self, Audience},
    canvas::{Canvas, Painter, Rect, TextSize, TextStyle},
    windows_list::{self, WindowId},
};

pub use file_drag::FileDrag;
use glass::{Glass, Glazier};
pub use input::{Button, Input, SurfaceId};
use input::{WINDOW_CLASS, register_class};
pub use keys::{Key, KeyPress};

/// Covers a screen that is turned off, which shows no frame.
const FRAME_TIMEOUT_MS: u32 = 100;

/// Screen rectangle in real pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// How a surface is shown as a whole, for example while it appears.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// 1 is the real size.
    pub scale: f32,
    /// The point that stays in place, from the top left corner of the surface.
    pub anchor: (f32, f32),
    pub opacity: f32,
    /// How far down it is from its real place. What leaves the window is cut.
    pub shift: f32,
}

/// Waits until the screen shows its next frame. It works on any thread.
pub fn wait_for_frame() {
    // SAFETY: no handle is passed.
    unsafe { DCompositionWaitForCompositorClock(None, FRAME_TIMEOUT_MS) };
}

/// Where the pointer is, in real pixels.
///
/// # Errors
/// Fails while Windows shows its own secure screen.
pub fn pointer_position() -> Result<(i32, i32)> {
    let mut position = POINT::default();
    // SAFETY: `position` outlives the call, which only writes to it.
    unsafe { GetCursorPos(&raw mut position) }?;
    Ok((position.x, position.y))
}

/// Creates surfaces that share one painter.
pub struct Compositor {
    painter: Rc<Painter>,
    device: IDCompositionDesktopDevice,
    glazier: Rc<Glazier>,
}

impl Compositor {
    /// # Errors
    /// Fails when Windows cannot create the composition device or the window class.
    pub fn new(painter: Rc<Painter>) -> Result<Self> {
        // SAFETY: the painter's Direct2D device is live.
        let device = unsafe { DCompositionCreateDevice2(&painter.d2d) }?;
        register_class()?;
        Ok(Self {
            painter,
            device,
            glazier: Rc::new(Glazier::new()?),
        })
    }

    /// Creates a hidden surface. `title` is what screen readers announce.
    ///
    /// # Errors
    /// Fails when Windows cannot create the window.
    pub fn surface(&self, title: &str, bounds: Bounds, scale: f32) -> Result<Surface> {
        self.create((title, WINDOW_EX_STYLE(0)), bounds, scale)
    }

    /// Creates a hidden surface that lets every click through to what is behind it.
    ///
    /// # Errors
    /// Fails when Windows cannot create the window.
    pub fn untouchable_surface(&self, bounds: Bounds, scale: f32) -> Result<Surface> {
        self.create(("", WS_EX_LAYERED | WS_EX_TRANSPARENT), bounds, scale)
    }

    fn create(
        &self,
        (title, touch): (&str, WINDOW_EX_STYLE),
        bounds: Bounds,
        scale: f32,
    ) -> Result<Surface> {
        // SAFETY: a null name returns this executable's module.
        let module = unsafe { GetModuleHandleW(None) }?;
        let title = HSTRING::from(title);
        // SAFETY: the class is registered and the title outlives the call.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | touch,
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
        let visual: IDCompositionVisual3 = unsafe { self.device.CreateVisual() }?.cast()?;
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
            glazier: Rc::clone(&self.glazier),
            glass: None,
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
        file_drag::refuse(self.0);
        input::let_through(self.0, Vec::new());
        automation::disconnect(self.0);
        // SAFETY: the window was created on this thread (it is not Send) and dies only here.
        let _destroyed = unsafe { DestroyWindow(self.0) };
    }
}

/// A window of the bar. Changes appear after [`Compositor::commit`].
pub struct Surface {
    painter: Rc<Painter>,
    device: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    visual: IDCompositionVisual3,
    clip: RoundedClip,
    content: Option<(IDCompositionSurface, u32, u32)>,
    glazier: Rc<Glazier>,
    glass: Option<Glass>,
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
        let is_read = self.audience() == Audience::Present;
        // SAFETY: `offset` outlives the call; a null rectangle means the whole surface.
        let drawing: ID2D1DeviceContext = unsafe { content.BeginDraw(None, &raw mut offset) }?;
        let drawn = Canvas::new(&self.painter, drawing, self.scale, (offset.x, offset.y)).and_then(
            |mut canvas| {
                if is_read {
                    canvas.listen();
                }
                draw(&canvas)
            },
        );
        // SAFETY: matches the BeginDraw above, whatever the drawing returned.
        unsafe { content.EndDraw() }?;
        drawn
    }

    /// Hides the surface and gives its pixels back. It must be drawn again before it is shown.
    pub fn put_away(&mut self) {
        self.set_visible(false);
        self.content = None;
        // SAFETY: a null content is allowed and detaches the surface.
        // A failure only keeps the pixels until the next drawing.
        let _is_released = unsafe { self.visual.SetContent(None) };
    }

    /// Blurs what is behind this part of the surface, under what is drawn. An empty part takes the glass away.
    ///
    /// # Errors
    /// Fails when the composition device is lost.
    pub fn set_glass(&mut self, area: Rect, radius: f32) -> Result<()> {
        self.set_glasses(&[area], radius)
    }

    /// Like [`Surface::set_glass`], for several parts.
    ///
    /// # Errors
    /// Fails when the composition device is lost.
    pub fn set_glasses(&mut self, areas: &[Rect], radius: f32) -> Result<()> {
        let glass = match &mut self.glass {
            Some(glass) => glass,
            None if areas.iter().all(|area| area.width <= 0.0) => return Ok(()),
            empty => empty.insert(self.glazier.glaze(self.window.0)?),
        };
        let scale = self.scale;
        let pixels: Vec<Rect> = areas
            .iter()
            .map(|area| {
                Rect::new(
                    area.x * scale,
                    area.y * scale,
                    area.width * scale,
                    area.height * scale,
                )
            })
            .collect();
        glass.cut(&pixels, radius * scale, scale)
    }

    /// Enlarges, shrinks or fades the surface with its glass, without drawing it again.
    ///
    /// # Errors
    /// Fails when the composition device is lost.
    pub fn set_pose(&self, pose: Pose) -> Result<()> {
        let anchor = (pose.anchor.0 * self.scale, pose.anchor.1 * self.scale);
        let shift = pose.shift * self.scale;
        let matrix = Matrix3x2 {
            m11: pose.scale,
            m12: 0.0,
            m21: 0.0,
            m22: pose.scale,
            m31: anchor.0 * (1.0 - pose.scale),
            m32: anchor.1.mul_add(1.0 - pose.scale, shift),
        };
        // The third version of a visual hides this function behind one in three dimensions.
        let flat: &IDCompositionVisual = &self.visual;
        // SAFETY: the visual is live and the matrix outlives the call.
        unsafe { flat.SetTransform2(&raw const matrix) }?;
        // SAFETY: the visual is live.
        unsafe { self.visual.SetOpacity2(pose.opacity) }?;
        match &self.glass {
            Some(glass) => glass.pose(Pose {
                anchor,
                shift,
                ..pose
            }),
            None => Ok(()),
        }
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
        self.position(bounds, scale, SET_WINDOW_POS_FLAGS::default())
    }

    fn position(&mut self, bounds: Bounds, scale: f32, order: SET_WINDOW_POS_FLAGS) -> Result<()> {
        // SAFETY: the window is live and owned by this thread.
        unsafe {
            SetWindowPos(
                self.window.0,
                Some(HWND_TOPMOST),
                bounds.x,
                bounds.y,
                i32::try_from(bounds.width).unwrap_or(i32::MAX),
                i32::try_from(bounds.height).unwrap_or(i32::MAX),
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | order,
            )
        }?;
        self.bounds = bounds;
        self.scale = scale;
        Ok(())
    }

    /// Moves or resizes the window like [`Surface::place`], but leaves it under what covers it.
    ///
    /// # Errors
    /// Fails when Windows refuses the position.
    pub fn place_in_order(&mut self, bounds: Bounds, scale: f32) -> Result<()> {
        self.position(bounds, scale, SWP_NOZORDER)
    }

    /// Comes in front of the other windows of the bar.
    ///
    /// # Errors
    /// Fails when Windows refuses.
    pub fn raise(&self) -> Result<()> {
        // SAFETY: the window is live and owned by this thread.
        Ok(unsafe {
            SetWindowPos(
                self.window.0,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
        }?)
    }

    /// Gives the pointer in these parts to the windows of the bar under this one.
    pub fn let_through(&self, parts: &[Rect]) {
        let scale = self.scale;
        let holes = parts.iter().map(|part| {
            Rect::new(
                part.x * scale,
                part.y * scale,
                part.width * scale,
                part.height * scale,
            )
        });
        input::let_through(self.window.0, holes.collect());
    }

    /// Goes just behind another window.
    ///
    /// # Errors
    /// Fails when the other window is gone.
    pub fn go_behind(&self, front: WindowId) -> Result<()> {
        // SAFETY: the window is live and owned by this thread; a stale `front` makes the call fail.
        unsafe {
            SetWindowPos(
                self.window.0,
                Some(front.handle()),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
        }?;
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
        windows_list::focus(self.window_id()).is_ok()
    }

    /// The window as others see it, for example to compare it with the foreground one.
    #[must_use]
    pub fn window_id(&self) -> WindowId {
        WindowId::from_handle(self.window.0)
    }

    /// Lets the user drop files on this surface. `callback` runs on this thread, from its message
    /// loop.
    ///
    /// # Errors
    /// Fails when Windows refuses the subscription, or when it is asked twice.
    pub fn accept_files(&self, callback: impl Fn(FileDrag) + 'static) -> Result<()> {
        file_drag::accept(self.window.0, callback)
    }

    pub(crate) fn handle(&self) -> HWND {
        self.window.0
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
