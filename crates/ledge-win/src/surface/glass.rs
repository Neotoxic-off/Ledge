//! A sheet of glass under a surface: Windows blurs what is behind it.

use windows::{
    System::DispatcherQueueController,
    UI::Composition::{
        CompositionRoundedRectangleGeometry, Compositor, ContainerVisual,
        Desktop::DesktopWindowTarget, SpriteVisual,
    },
    Win32::{
        Foundation::HWND,
        Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute},
        System::WinRT::{
            Composition::ICompositorDesktopInterop, CreateDispatcherQueueController, DQTAT_COM_STA,
            DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
        },
    },
    core::{BOOL, Interface},
};
use windows_numerics::{Vector2, Vector3};

use super::Pose;
use crate::{Result, canvas::Rect};

/// Makes the glass of every surface.
pub(super) struct Glazier {
    compositor: Compositor,
    /// The compositor sends its changes from this queue.
    _queue: DispatcherQueueController,
}

impl Glazier {
    pub fn new() -> Result<Self> {
        let options = DispatcherQueueOptions {
            dwSize: u32::try_from(size_of::<DispatcherQueueOptions>()).unwrap_or(0),
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        };
        // SAFETY: the options are complete and are copied by the call.
        let queue = unsafe { CreateDispatcherQueueController(options) }?;
        Ok(Self {
            compositor: Compositor::new()?,
            _queue: queue,
        })
    }

    /// Puts a sheet of glass under what the window already shows.
    pub fn glaze(&self, window: HWND) -> Result<Glass> {
        let is_asked = BOOL::from(true);
        // SAFETY: the window is live, and the value outlives the call, which receives its size.
        unsafe {
            DwmSetWindowAttribute(
                window,
                DWMWA_USE_HOSTBACKDROPBRUSH,
                (&raw const is_asked).cast(),
                u32::try_from(size_of::<BOOL>()).unwrap_or(0),
            )
        }?;
        let interop: ICompositorDesktopInterop = self.compositor.cast()?;
        // SAFETY: the window is live; its other target is above this one.
        let target = unsafe { interop.CreateDesktopWindowTarget(window, false) }?;
        let root = self.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let sheet = self.compositor.CreateSpriteVisual()?;
        sheet.SetBrush(&self.compositor.CreateHostBackdropBrush()?)?;
        let shape = self.compositor.CreateRoundedRectangleGeometry()?;
        let clip = self.compositor.CreateGeometricClipWithGeometry(&shape)?;
        sheet.SetClip(&clip)?;
        root.Children()?.InsertAtTop(&sheet)?;
        Ok(Glass {
            cut: None,
            root,
            sheet,
            shape,
            _target: target,
        })
    }
}

/// Everything is in real pixels.
pub(super) struct Glass {
    /// As it was last cut.
    cut: Option<(Rect, f32)>,
    root: ContainerVisual,
    sheet: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry,
    _target: DesktopWindowTarget,
}

impl Glass {
    pub fn cut(&mut self, area: Rect, radius: f32) -> Result<()> {
        if self.cut.replace((area, radius)) == Some((area, radius)) {
            return Ok(());
        }
        let size = Vector2 {
            x: area.width.max(0.0),
            y: area.height.max(0.0),
        };
        self.sheet.SetOffset(Vector3 {
            x: area.x,
            y: area.y,
            z: 0.0,
        })?;
        self.sheet.SetSize(size)?;
        self.shape.SetSize(size)?;
        Ok(self.shape.SetCornerRadius(Vector2 {
            x: radius,
            y: radius,
        })?)
    }

    pub fn pose(&self, pose: Pose) -> Result<()> {
        self.root.SetOffset(Vector3 {
            x: 0.0,
            y: pose.shift,
            z: 0.0,
        })?;
        self.root.SetCenterPoint(Vector3 {
            x: pose.anchor.0,
            y: pose.anchor.1,
            z: 0.0,
        })?;
        self.root.SetScale(Vector3 {
            x: pose.scale,
            y: pose.scale,
            z: 1.0,
        })?;
        Ok(self.root.SetOpacity(pose.opacity)?)
    }
}
