//! Where each pill goes on a screen.

use ledge_win::{appbar::Edge, canvas::whole_pixels, monitors::Monitor, surface::Bounds};

/// Height of every pill, in device-independent pixels.
pub const BAR_HEIGHT: f32 = 44.0;
/// The ends of a pill are round.
pub const RADIUS: f32 = BAR_HEIGHT / 2.0;
/// Between the bar and what answers to a click in it.
pub const SLOT_INSET: f32 = 4.0;
/// Space between the bar and the edge of the screen.
pub const EDGE_GAP: f32 = 8.0;
const PILL_GAP: f32 = 8.0;

/// The room that pills of these widths need, with the gaps around them.
pub fn width_of_row(widths: &[f32]) -> f32 {
    widths.iter().map(|width| width + PILL_GAP).sum::<f32>() + PILL_GAP
}

/// Centres pills of these widths on the screen and returns their places in real pixels. A joined
/// pill touches the one before it.
pub fn row(widths: &[f32], joined: &[bool], monitor: &Monitor, edge: Edge) -> Vec<Bounds> {
    let scale = monitor.scale;
    let height = to_pixels(BAR_HEIGHT, scale);
    let gap = to_pixels(PILL_GAP, scale);
    let margin = to_pixels(EDGE_GAP, scale);
    let widths: Vec<u32> = widths
        .iter()
        .map(|&width| to_pixels(width, scale))
        .collect();
    let gap_before = |index: usize| {
        let is_joined = joined.get(index).is_some_and(|&is_joined| is_joined);
        if index == 0 || is_joined { 0 } else { gap }
    };
    let gaps: u32 = (0..widths.len()).map(gap_before).sum();
    let total = widths.iter().sum::<u32>() + gaps;
    let screen = monitor.bounds;
    let top = match edge {
        Edge::Top => margin,
        Edge::Bottom => screen.height.saturating_sub(height + margin),
    };
    let mut left = screen.width.saturating_sub(total) / 2;
    widths
        .into_iter()
        .enumerate()
        .map(|(index, width)| {
            left += gap_before(index);
            let place = Bounds {
                x: screen.x.saturating_add_unsigned(left),
                y: screen.y.saturating_add_unsigned(top),
                width,
                height,
            };
            left += width;
            place
        })
        .collect()
}

/// The place of something of this size next to the bar: centred on a part of it, but inside the
/// screen.
pub fn beside(part: Bounds, size: (f32, f32), edge: Edge, monitor: &Monitor) -> Bounds {
    let pixels = |length| to_pixels(length, monitor.scale);
    let (width, height, gap) = (pixels(size.0), pixels(size.1), pixels(EDGE_GAP));
    let screen = monitor.bounds;
    let centre = part.x.saturating_add_unsigned(part.width / 2);
    let last = screen
        .x
        .saturating_add_unsigned(screen.width.saturating_sub(width + gap));
    let first = screen.x.saturating_add_unsigned(gap).min(last);
    Bounds {
        x: centre.saturating_sub_unsigned(width / 2).clamp(first, last),
        y: match edge {
            Edge::Bottom => part.y.saturating_sub_unsigned(height + gap),
            Edge::Top => part.y.saturating_add_unsigned(part.height + gap),
        },
        width,
        height,
    }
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
    fn a_row_is_as_wide_as_its_pills_and_the_gaps_between_them() {
        let alone = width_of_row(&[100.0]);
        let both = width_of_row(&[100.0, 50.0]);
        assert!(alone >= 100.0 && both > alone + 50.0, "{alone} {both}");
    }

    #[test]
    fn row_is_centred_and_keeps_the_gaps() {
        let places = row(&[100.0, 200.0], &[], &portrait_screen(), Edge::Bottom);
        let left: Vec<i32> = places.iter().map(|place| place.x).collect();
        assert_eq!(left, [-1080 + 386, -1080 + 386 + 108]);
        assert!(places.iter().all(|place| place.y == -418 + 1920 - 52));
    }

    #[test]
    fn a_joined_pill_touches_the_one_before_it() {
        let widths = [100.0, 200.0, 60.0];
        let places = row(
            &widths,
            &[false, true, false],
            &portrait_screen(),
            Edge::Bottom,
        );
        let ends: Vec<i32> = places
            .iter()
            .map(|place| place.x.saturating_add_unsigned(place.width))
            .collect();
        assert_eq!(places[1].x, ends[0]);
        assert_eq!(places[2].x, ends[1] + 8);
    }

    #[test]
    fn what_is_beside_the_bar_stays_on_the_screen() {
        let part = Bounds {
            x: -1080,
            y: 1462,
            width: 40,
            height: 40,
        };
        let above = beside(part, (200.0, 100.0), Edge::Bottom, &portrait_screen());
        assert_eq!((above.x, above.y), (-1072, 1354));
        let below = beside(part, (200.0, 100.0), Edge::Top, &portrait_screen());
        assert_eq!(below.y, 1510);
    }

    #[test]
    fn row_wider_than_the_screen_starts_at_its_left_edge() {
        let places = row(&[4000.0], &[], &portrait_screen(), Edge::Top);
        assert_eq!((places[0].x, places[0].y), (-1080, -410));
    }
}
