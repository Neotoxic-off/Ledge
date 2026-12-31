//! Pictures of the interface, drawn in memory, to judge its look without a screen.
//!
//! `cargo test -p ledge pictures -- --ignored` writes them to the folder in `LEDGE_PICTURES`.

use std::{error::Error, fs, path::PathBuf};

use ledge_core::settings::Look;
use ledge_win::{
    Result,
    canvas::{Canvas, Painter, whole_pixels},
};

use crate::ui::{Attention, Theme, Ui};

pub type Outcome = std::result::Result<(), Box<dyn Error>>;

/// Twice the usual size, to see the edges.
const SCALE: f32 = 2.0;

pub fn theme() -> Theme {
    Theme::new(&Look::default(), None)
}

/// Writes premultiplied BGRA rows. The name of the file tells the size.
pub fn save(
    name: &str,
    (width, height): (f32, f32),
    draw: impl FnOnce(&Canvas<'_>) -> Result<()>,
) -> Outcome {
    let folder = PathBuf::from(std::env::var("LEDGE_PICTURES")?);
    let (width, height) = (whole_pixels(width * SCALE), whole_pixels(height * SCALE));
    let pixels = Painter::new()?.render(width, height, SCALE, draw)?;
    fs::create_dir_all(&folder)?;
    fs::write(folder.join(format!("{name}-{width}x{height}.bgra")), pixels)?;
    Ok(())
}

/// Nothing is under the pointer.
pub fn quiet_ui<'frame, 'painter, A>(
    canvas: &'frame Canvas<'painter>,
    theme: Theme,
) -> Ui<'frame, 'painter, A> {
    let attention = Attention {
        pointer: None,
        focus: None,
        shows_focus: false,
    };
    Ui::new(canvas, theme, attention)
}
