//! The picture of the user, drawn behind the panels.

use std::cell::OnceCell;

use ledge_win::{
    Result,
    apps::Icon,
    canvas::{Canvas, Image, Rect},
};

pub struct Backdrop {
    /// A square.
    picture: Icon,
    /// Kept between drawings.
    loaded: OnceCell<Image>,
}

impl Backdrop {
    pub const fn new(picture: Icon) -> Self {
        Self {
            picture,
            loaded: OnceCell::new(),
        }
    }

    /// Covers `area` with the centre of the picture.
    pub fn draw(&self, canvas: &Canvas<'_>, area: Rect) -> Result<()> {
        let image = if let Some(image) = self.loaded.get() {
            image
        } else {
            let image = canvas.load(&self.picture)?;
            self.loaded.get_or_init(|| image)
        };
        canvas.clipped(area, |canvas| canvas.image(image, cover(area), 1.0));
        Ok(())
    }
}

/// The smallest square around `area`, with the same centre.
fn cover(area: Rect) -> Rect {
    let edge = area.width.max(area.height);
    Rect::new(
        area.x + (area.width - edge) / 2.0,
        area.y + (area.height - edge) / 2.0,
        edge,
        edge,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_keeps_its_proportions() {
        let tall = cover(Rect::new(10.0, 20.0, 100.0, 300.0));
        assert_eq!(tall, Rect::new(-90.0, 20.0, 300.0, 300.0));
    }
}
