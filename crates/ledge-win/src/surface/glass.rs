//! A sheet of glass under a surface: Windows blurs what is behind it.

use windows::{
    System::DispatcherQueueController,
    UI::Color as UiColor,
    UI::Composition::{
        CompositionDropShadowSourcePolicy, CompositionRoundedRectangleGeometry, Compositor,
        ContainerVisual, Desktop::DesktopWindowTarget, DropShadow, LayerVisual, SpriteVisual,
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
const SHADOW_DROP: f32 = 6.0;
const SHADOW_OPACITY: f32 = 0.3;
/// Windows cuts a shadow at the bounds of its layer: the layer is larger than the sheet by this much on each side.
const SHADOW_ROOM: f32 = SHADOW_BLUR + SHADOW_DROP;
/// The black that casts the shadow stays this far inside the sheet, in real pixels: at the same size, it showed
/// through the smoothed edge as a dark line.
const HIDDEN_EDGE: f32 = 2.0;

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

    /// Puts glass under what the window already shows. It has no sheet yet.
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
        Ok(Glass {
            compositor: self.compositor.clone(),
            root,
            sheets: Vec::new(),
            _target: target,
        })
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
    compositor: Compositor,
    root: ContainerVisual,
    sheets: Vec<Sheet>,
    _target: DesktopWindowTarget,
}

impl Glass {
    /// Cuts one sheet for each area. `scale` is the size of a device-independent pixel, for the shadows.
    pub fn cut(&mut self, areas: &[Rect], radius: f32, scale: f32) -> Result<()> {
        while self.sheets.len() < areas.len() {
            let sheet = Sheet::new(&self.compositor)?;
            // Every shadow lies under every sheet: islands do not darken each other.
            self.root.Children()?.InsertAtBottom(&sheet.layer)?;
            self.root.Children()?.InsertAtTop(&sheet.pane)?;
            self.sheets.push(sheet);
        }
        let none = Rect::new(0.0, 0.0, 0.0, 0.0);
        let areas = areas.iter().copied().chain(std::iter::repeat(none));
        for (sheet, area) in self.sheets.iter_mut().zip(areas) {
            sheet.cut(area, radius, scale)?;
        }
        Ok(())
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

struct Sheet {
    /// As it was last cut.
    cut: Option<(Rect, f32, f32)>,
    pane: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry,
    layer: LayerVisual,
    /// A black copy of the sheet, hidden under it: its shadow is what shows around the sheet.
    caster: SpriteVisual,
    caster_shape: CompositionRoundedRectangleGeometry,
    shadow: DropShadow,
}

impl Sheet {
    fn new(compositor: &Compositor) -> Result<Self> {
        let (pane, shape) = shaped(compositor)?;
        pane.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
        let (caster, caster_shape) = shaped(compositor)?;
        caster.SetBrush(&compositor.CreateColorBrushWithColor(BLACK)?)?;
        let shadow = compositor.CreateDropShadow()?;
        shadow.SetColor(BLACK)?;
        // Without it, Windows casts the shadow of the whole rectangle of the layer.
        shadow.SetSourcePolicy(CompositionDropShadowSourcePolicy::InheritFromVisualContent)?;
        let layer = compositor.CreateLayerVisual()?;
        layer.SetShadow(&shadow)?;
        // The opacity of the shadow itself changed nothing on the screen.
        layer.SetOpacity(SHADOW_OPACITY)?;
        layer.Children()?.InsertAtTop(&caster)?;
        Ok(Self {
            cut: None,
            pane,
            shape,
            layer,
            caster,
            caster_shape,
            shadow,
        })
    }

    fn cut(&mut self, area: Rect, radius: f32, scale: f32) -> Result<()> {
        if self.cut.replace((area, radius, scale)) == Some((area, radius, scale)) {
            return Ok(());
        }
        let corner = Vector3 {
            x: area.x,
            y: area.y,
            z: 0.0,
        };
        self.pane.SetOffset(corner)?;
        self.pane.SetSize(size_of_sheet(area, 0.0))?;
        self.shape.SetSize(size_of_sheet(area, 0.0))?;
        self.shape.SetCornerRadius(both(radius))?;
        let room = SHADOW_ROOM * scale;
        self.layer.SetOffset(Vector3 {
            x: area.x - room,
            y: area.y - room,
            z: 0.0,
        })?;
        self.layer.SetSize(size_of_sheet(area, -room))?;
        self.caster.SetOffset(Vector3 {
            x: room,
            y: room,
            z: 0.0,
        })?;
        self.caster.SetSize(size_of_sheet(area, 0.0))?;
        self.caster_shape.SetOffset(both(HIDDEN_EDGE))?;
        self.caster_shape
            .SetSize(size_of_sheet(area, HIDDEN_EDGE))?;
        self.caster_shape
            .SetCornerRadius(both((radius - HIDDEN_EDGE).max(0.0)))?;
        self.shadow.SetBlurRadius(SHADOW_BLUR * scale)?;
        Ok(self.shadow.SetOffset(Vector3 {
            x: 0.0,
            y: SHADOW_DROP * scale,
            z: 0.0,
        })?)
    }
}

/// A visual with round corners, and what gives it its shape.
fn shaped(compositor: &Compositor) -> Result<(SpriteVisual, CompositionRoundedRectangleGeometry)> {
    let visual = compositor.CreateSpriteVisual()?;
    let shape = compositor.CreateRoundedRectangleGeometry()?;
    visual.SetClip(&compositor.CreateGeometricClipWithGeometry(&shape)?)?;
    Ok((visual, shape))
}

fn size_of_sheet(area: Rect, inset: f32) -> Vector2 {
    Vector2 {
        x: (area.width - 2.0 * inset).max(0.0),
        y: (area.height - 2.0 * inset).max(0.0),
    }
}

const fn both(length: f32) -> Vector2 {
    Vector2 {
        x: length,
        y: length,
    }
}
