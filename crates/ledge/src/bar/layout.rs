//! Where each pill goes on a screen.

use ledge_win::{appbar::Edge, canvas::whole_pixels, monitors::Monitor, surface::Bounds};

/// Height of every pill, in device-independent pixels.
pub const BAR_HEIGHT: f32 = 40.0;
/// Space between the bar and the edge of the screen.
pub const EDGE_GAP: f32 = 6.0;
const PILL_GAP: f32 = 8.0;

/// Centres pills of these widths on the screen and returns their places in real pixels.
pub fn row(widths: &[f32], monitor: &Monitor, edge: Edge) -> Vec<Bounds> {
    let scale = monitor.scale;
    let height = to_pixels(BAR_HEIGHT, scale);
    let gap = to_pixels(PILL_GAP, scale);
    let margin = to_pixels(EDGE_GAP, scale);
    let widths: Vec<u32> = widths
        .iter()
        .map(|&width| to_pixels(width, scale))
        .collect();
    let gaps = gap * u32::try_from(widths.len().saturating_sub(1)).unwrap_or(0);
    let total = widths.iter().sum::<u32>() + gaps;
    let screen = monitor.bounds;
    let top = match edge {
        Edge::Top => margin,
        Edge::Bottom => screen.height.saturating_sub(height + margin),
    };
    let mut left = screen.width.saturating_sub(total) / 2;
    widths
        .into_iter()
        .map(|width| {
            let place = Bounds {
                x: screen.x.saturating_add_unsigned(left),
                y: screen.y.saturating_add_unsigned(top),
                width,
                height,
            };
            left += width + gap;
            place
        })
        .collect()
}

/// Converts a size in device-independent pixels to real pixels.
pub fn to_pixels(size: f32, scale: f32) -> u32 {
    whole_pixels(size * scale)
}

#[cfg(test)]
mod tests {
    use ledge_win::monitors::MonitorRole;

    use super::*;

    fn portrait_screen() -> Monitor {
        Monitor {
            name: String::new(),
            role: MonitorRole::Secondary,
            bounds: Bounds {
                x: -1080,
                y: -418,
                width: 1080,
                height: 1920,
            },
            scale: 1.0,
        }
    }

    #[test]
    fn row_is_centred_and_keeps_the_gaps() {
        let places = row(&[100.0, 200.0], &portrait_screen(), Edge::Bottom);
        let left: Vec<i32> = places.iter().map(|place| place.x).collect();
        assert_eq!(left, [-1080 + 386, -1080 + 386 + 108]);
        assert!(places.iter().all(|place| place.y == -418 + 1920 - 46));
    }

    #[test]
    fn row_wider_than_the_screen_starts_at_its_left_edge() {
        let places = row(&[4000.0], &portrait_screen(), Edge::Top);
        assert_eq!((places[0].x, places[0].y), (-1080, -412));
    }
}
