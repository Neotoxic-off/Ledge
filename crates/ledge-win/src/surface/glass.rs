//! A sheet of glass under a surface: Windows blurs what is behind it.

use windows::{
    System::DispatcherQueueController,
    UI::Color as UiColor,
    UI::Composition::{
        CompositionRoundedRectangleGeometry, Compositor, ContainerVisual,
        Desktop::DesktopWindowTarget, DropShadow, LayerVisual, SpriteVisual,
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

/// The shadow under a sheet, in device-independent pixels.
const SHADOW_BLUR: f32 = 28.0;
const SHADOW_DROP: f32 = 8.0;
const SHADOW_OPACITY: f32 = 0.5;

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
        let (layer, caster, shadow) = self.cast(&shape)?;
        root.Children()?.InsertAtTop(&layer)?;
        root.Children()?.InsertAtTop(&sheet)?;
        Ok(Glass {
            cut: None,
            root,
            sheet,
            shape,
            layer,
            caster,
            shadow,
            _target: target,
        })
    }

    /// A black copy of the sheet, hidden under it: its shadow is what shows around the sheet.
    fn cast(
        &self,
        shape: &CompositionRoundedRectangleGeometry,
    ) -> Result<(LayerVisual, SpriteVisual, DropShadow)> {
        let caster = self.compositor.CreateSpriteVisual()?;
        let black = self.compositor.CreateColorBrushWithColor(BLACK)?;
        caster.SetBrush(&black)?;
        caster.SetClip(&self.compositor.CreateGeometricClipWithGeometry(shape)?)?;
        let shadow = self.compositor.CreateDropShadow()?;
        shadow.SetColor(BLACK)?;
        shadow.SetOpacity(SHADOW_OPACITY)?;
        let layer = self.compositor.CreateLayerVisual()?;
        layer.SetShadow(&shadow)?;
        layer.Children()?.InsertAtTop(&caster)?;
        Ok((layer, caster, shadow))
    }
}

const BLACK: UiColor = UiColor {
    A: u8::MAX,
    R: 0,
    G: 0,
    B: 0,
};

/// Everything is in real pixels.
pub(super) struct Glass {
    /// As it was last cut.
    cut: Option<(Rect, f32, f32)>,
    root: ContainerVisual,
    sheet: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry,
    layer: LayerVisual,
    caster: SpriteVisual,
    shadow: DropShadow,
    _target: DesktopWindowTarget,
}

impl Glass {
    /// `scale` is the size of a device-independent pixel, for the shadow.
    pub fn cut(&mut self, area: Rect, radius: f32, scale: f32) -> Result<()> {
        if self.cut.replace((area, radius, scale)) == Some((area, radius, scale)) {
            return Ok(());
        }
        let size = Vector2 {
            x: area.width.max(0.0),
            y: area.height.max(0.0),
        };
        let corner = Vector3 {
            x: area.x,
            y: area.y,
            z: 0.0,
        };
        self.sheet.SetOffset(corner)?;
        self.sheet.SetSize(size)?;
        self.layer.SetOffset(corner)?;
        self.layer.SetSize(size)?;
        self.caster.SetSize(size)?;
        self.shadow.SetBlurRadius(SHADOW_BLUR * scale)?;
        self.shadow.SetOffset(Vector3 {
            x: 0.0,
            y: SHADOW_DROP * scale,
            z: 0.0,
        })?;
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
