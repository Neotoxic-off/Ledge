//! Drawing for the bar and its panels.

mod curve;
mod drawing;
mod geometry;
mod heard;
mod painter;
mod text;
mod text_map;

pub use drawing::Canvas;
pub(crate) use geometry::to_f32;
pub use geometry::{Color, Rect, whole_pixels};
pub use heard::{Heard, HeardText};
pub use painter::{Image, Painter};
pub use text::{Align, Flow, Font, TextSize, TextStyle, Weight};
pub use text_map::TextMap;

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

    fn pixel(pixels: &[u8], width: usize, x: usize, y: usize) -> &[u8] {
        let start = (y * width + x) * 4;
        &pixels[start..start + 4]
    }

    #[test]
    fn fill_colours_the_inside_and_leaves_the_outside_transparent() -> TestResult {
        let painter = Painter::new()?;
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let pixels = painter.render(20, 20, 1.0, |canvas| {
            canvas.fill(Rect::new(5.0, 5.0, 10.0, 10.0), 0.0, red);
            Ok(())
        })?;
        assert_eq!(pixel(&pixels, 20, 10, 10), [0, 0, 255, 255]);
        assert_eq!(pixel(&pixels, 20, 1, 1), [0, 0, 0, 0]);
        Ok(())
    }

    #[test]
    fn scale_enlarges_the_drawing() -> TestResult {
        let painter = Painter::new()?;
        let pixels = painter.render(20, 20, 2.0, |canvas| {
            canvas.fill(Rect::new(0.0, 0.0, 5.0, 5.0), 0.0, Color::WHITE);
            Ok(())
        })?;
        assert_eq!(pixel(&pixels, 20, 9, 9), [255; 4]);
        assert_eq!(pixel(&pixels, 20, 11, 11), [0; 4]);
        Ok(())
    }

    #[test]
    fn longer_text_measures_wider() -> TestResult {
        let painter = Painter::new()?;
        let style = TextStyle {
            font: Font::Text,
            size: 13.0,
            weight: Weight::Regular,
            align: Align::Left,
            color: Color::WHITE,
            flow: Flow::Line,
        };
        let short = painter.measure("12:00", &style, 500.0)?.width;
        let long = painter.measure("Thursday 12:00", &style, 500.0)?.width;
        assert!(short > 0.0 && long > short);
        Ok(())
    }

    #[test]
    fn image_with_wrong_size_is_refused() -> TestResult {
        let painter = Painter::new()?;
        assert!(matches!(
            painter.image(&[0; 8], 2, 2),
            Err(crate::Error::ImageSize)
        ));
        Ok(())
    }
}
