//! The path of a window between its place and its icon.

use ledge_win::{canvas::whole_pixels, surface::Bounds, window_flight::Pose};

use crate::panel::to_single;

/// Progress is counted in whole parts of this.
const WHOLE: i32 = 10_000;
/// The picture fades during the part of the travel that is nearest to the icon.
const FADE: i32 = 3_000;
const OPAQUE: i32 = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlightPath {
    pub icon: Bounds,
    pub window: Bounds,
}

impl FlightPath {
    /// The smallest rectangle that contains the whole path.
    pub fn area(self) -> Bounds {
        let (icon, window) = (self.icon, self.window);
        let (x, y) = (icon.x.min(window.x), icon.y.min(window.y));
        let right = right_of(icon).max(right_of(window));
        let bottom = bottom_of(icon).max(bottom_of(window));
        Bounds {
            x,
            y,
            width: right.abs_diff(x),
            height: bottom.abs_diff(y),
        }
    }

    /// The longest distance that a side travels, in real pixels.
    pub fn length(self) -> i32 {
        let (icon, window) = (self.icon, self.window);
        [
            icon.x.abs_diff(window.x),
            icon.y.abs_diff(window.y),
            right_of(icon).abs_diff(right_of(window)),
            bottom_of(icon).abs_diff(bottom_of(window)),
        ]
        .into_iter()
        .max()
        .map_or(0, u32::cast_signed)
    }

    /// 0 is the icon, 1 the window.
    pub fn pose(self, progress: f64) -> Pose {
        let parts = to_single(progress.clamp(0.0, 1.0)) * 10_000.0;
        let parts = whole_pixels(parts).cast_signed();
        let blend = |from: i32, to: i32| from + (to - from) * parts / WHOLE;
        let size = |from: u32, to: u32| blend(from.cast_signed(), to.cast_signed()).unsigned_abs();
        let (icon, window) = (self.icon, self.window);
        let opacity = (parts * OPAQUE / FADE).min(OPAQUE);
        Pose {
            place: Bounds {
                x: blend(icon.x, window.x),
                y: blend(icon.y, window.y),
                width: size(icon.width, window.width),
                height: size(icon.height, window.height),
            },
            opacity: u8::try_from(opacity).unwrap_or(u8::MAX),
        }
    }
}

const fn right_of(bounds: Bounds) -> i32 {
    bounds.x.saturating_add_unsigned(bounds.width)
}

const fn bottom_of(bounds: Bounds) -> i32 {
    bounds.y.saturating_add_unsigned(bounds.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: FlightPath = FlightPath {
        icon: Bounds {
            x: 900,
            y: 1030,
            width: 40,
            height: 40,
        },
        window: Bounds {
            x: -100,
            y: 30,
            width: 1240,
            height: 840,
        },
    };

    #[test]
    fn a_path_starts_at_the_icon_and_ends_at_the_window() {
        assert_eq!(PATH.pose(0.0).place, PATH.icon);
        assert_eq!(PATH.pose(1.0).place, PATH.window);
        assert_eq!(PATH.pose(1.2), PATH.pose(1.0));
        let middle = PATH.pose(0.5).place;
        assert_eq!((middle.x, middle.y, middle.width), (400, 530, 640));
    }

    #[test]
    fn a_window_fades_only_near_its_icon() {
        let opacity = [0.0, 0.15, 0.3, 1.0].map(|progress| PATH.pose(progress).opacity);
        assert_eq!(opacity, [0, 127, 255, 255]);
    }

    #[test]
    fn the_area_contains_both_ends() {
        let area = Bounds {
            x: -100,
            y: 30,
            width: 1240,
            height: 1040,
        };
        assert_eq!(PATH.area(), area);
        assert_eq!(PATH.length(), 1000);
    }
}
