//! The pointers drawn for Ledge. The user's own come back when Ledge closes.

mod shapes;

use std::{cell::Cell, path::PathBuf};

use ledge_core::{spring::Motion, switch::Switch};
use ledge_win::{
    Result,
    canvas::{Canvas, Color, Painter, whole_pixels},
    pointers::{self, FrameTime, Hotspot, PointerImage, PointerShape},
};

use shapes::{Drawing, Paint, Phase, Piece, SIDE, drawing_of, is_animated};

const OUTLINE: f32 = 3.0;
/// A cycle of one second and a half, at 30 images per second.
const FRAMES: u8 = 45;
const FRAME_TIME: FrameTime = FrameTime(2);

/// What the pointers of Windows were replaced with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Shown {
    #[default]
    Windows,
    Still,
    Moving,
}

pub struct Pointers {
    shown: Cell<Shown>,
    /// Exists only while an animated pointer is handed to Windows.
    scratch: PathBuf,
}

impl Pointers {
    pub fn new(scratch: PathBuf) -> Self {
        Self {
            shown: Cell::default(),
            scratch,
        }
    }

    /// Replaces the pointers or gives them back, when the settings have changed.
    // shortcut: 32 dip at the scale of the primary screen, extend when the user enlarges the
    // pointers in the settings of Windows.
    pub fn follow(
        &self,
        (switch, motion): (Switch, Motion),
        painter: &Painter,
        scale: f32,
    ) -> Result<()> {
        let wanted = match (switch, motion) {
            (Switch::Off, _) => Shown::Windows,
            (Switch::On, Motion::Off) => Shown::Still,
            (Switch::On, _) => Shown::Moving,
        };
        if self.shown.replace(wanted) == wanted {
            return Ok(());
        }
        if wanted == Shown::Windows {
            return pointers::restore();
        }
        for shape in PointerShape::ALL {
            if wanted == Shown::Moving && is_animated(shape) {
                let frames = (0..FRAMES)
                    .map(|frame| Phase(f32::from(frame) / f32::from(FRAMES)))
                    .map(|phase| image_of(shape, phase, painter, scale))
                    .collect::<Result<Vec<_>>>()?;
                pointers::replace_with_frames(shape, (&frames, FRAME_TIME), &self.scratch)?;
            } else {
                let still = image_of(shape, Phase::STILL, painter, scale)?;
                pointers::replace_with_image(shape, &still)?;
            }
        }
        Ok(())
    }
}

fn image_of(
    shape: PointerShape,
    phase: Phase,
    painter: &Painter,
    scale: f32,
) -> Result<PointerImage> {
    let drawing = drawing_of(shape, phase);
    let side = whole_pixels(SIDE * scale);
    let pixels = painter.render(side, side, scale, |canvas| draw(canvas, &drawing))?;
    Ok(PointerImage {
        width: side,
        height: side,
        hotspot: Hotspot {
            x: whole_pixels(drawing.tip.0 * scale),
            y: whole_pixels(drawing.tip.1 * scale),
        },
        pixels,
    })
}

/// Every outline comes first, so that touching pieces read as one shape.
fn draw(canvas: &Canvas, drawing: &Drawing) -> Result<()> {
    for Piece { corners, .. } in &drawing.pieces {
        canvas.polygon_outline(corners, OUTLINE, Color::WHITE)?;
    }
    for Piece { corners, paint } in &drawing.pieces {
        canvas.polygon(corners, color_of(*paint))?;
    }
    Ok(())
}

const fn color_of(paint: Paint) -> Color {
    match paint {
        Paint::Ink => Color::from_rgb(0x0C, 0x0D, 0x0F),
        Paint::Accent => Color::from_rgb(0x35, 0xCD, 0xB4),
    }
}
