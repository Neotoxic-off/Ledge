//! Where a panel goes on the screen and how much of it is visible while it moves.

use ledge_win::{
    appbar::Edge,
    canvas::Rect,
    ease_of_access::TextScale,
    monitors::Monitor,
    surface::{Bounds, Pose},
};

use crate::{
    bar::{PILL_RADIUS, to_pixels},
    ui::to_dip,
};

/// Space between the pill and the panel.
const GAP: f32 = 10.0;
/// The window is larger than the panel, for its shadow and its bounce.
pub const MARGIN: f32 = 40.0;
/// The size of a panel that starts to open.
const SMALLEST: f32 = 0.92;
/// The panel is solid long before it has its size.
const FADE: f32 = 4.0;
const SCREEN_MARGIN: f32 = 8.0;
/// How far under its place the content starts when a pill turns into a panel.
const RISE: f32 = 28.0;
/// The part of the way when the content starts to show, and how fast it does then.
const CONTENT_START: f32 = 0.45;
const CONTENT_FADE: f32 = 2.4;

/// Size of a panel, in device-independent pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelSize {
    pub width: f32,
    pub height: f32,
}

impl PanelSize {
    pub const fn area(self) -> Rect {
        Rect::new(0.0, 0.0, self.width, self.height)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// The window of the panel, margins included, in real pixels.
    pub body: Bounds,
    /// Where the bar is: the panel grows away from it.
    edge: Edge,
    size: PanelSize,
    /// The middle of the pill, from the left side of the window: the panel comes out of it.
    source: f32,
    /// The pill in the window, when the panel is this pill grown large.
    pill: Option<Rect>,
}

/// A panel while it opens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub area: Rect,
    pub radius: f32,
    /// How far under its place the content is.
    pub sink: f32,
    pub opacity: f32,
}

/// The screen as a panel sees it when it grows with the texts of Windows: as far as the room next
/// to the pill allows, so that nothing is cut that was not before.
pub fn enlarged(
    (pill, edge): (Bounds, Edge),
    monitor: &Monitor,
    size: PanelSize,
    wanted: TextScale,
) -> Monitor {
    let screen = monitor.bounds;
    let room = match edge {
        Edge::Bottom => pill.y - screen.y,
        Edge::Top => {
            let below = pill.y.saturating_add_unsigned(pill.height);
            screen.y.saturating_add_unsigned(screen.height) - below
        }
    };
    let width = to_dip(screen.width.cast_signed(), monitor.scale);
    let height = to_dip(room, monitor.scale);
    let across = width / (size.width + 2.0 * SCREEN_MARGIN);
    let away = height / (size.height + GAP + SCREEN_MARGIN);
    Monitor {
        scale: monitor.scale * wanted.at_most(across.min(away)),
        ..monitor.clone()
    }
}

impl Placement {
    /// The panel covers the pill and stands on the line of the bar.
    pub fn over(pill: Bounds, edge: Edge, monitor: &Monitor, size: PanelSize) -> Self {
        let mut placement = Self::beside(pill, edge, monitor, size);
        let step = to_pixels(GAP, monitor.scale).saturating_add(pill.height);
        let body = &mut placement.body;
        body.y = match edge {
            Edge::Bottom => body.y.saturating_add_unsigned(step),
            Edge::Top => body.y.saturating_sub_unsigned(step),
        };
        let dip = |pixels: i32| to_dip(pixels, monitor.scale);
        placement.pill = Some(Rect::new(
            dip(pill.x - body.x),
            dip(pill.y - body.y),
            dip(pill.width.cast_signed()),
            dip(pill.height.cast_signed()),
        ));
        placement
    }

    /// Centres the panel on the pill, without leaving the screen.
    pub fn beside(pill: Bounds, edge: Edge, monitor: &Monitor, size: PanelSize) -> Self {
        let scale = monitor.scale;
        let pixels = |value: f32| to_pixels(value, scale).cast_signed();
        let (width, pill_width) = (pixels(size.width), pill.width.cast_signed());
        let screen = monitor.bounds;
        let first = screen.x + pixels(SCREEN_MARGIN);
        let last = screen.x + screen.width.cast_signed() - pixels(SCREEN_MARGIN) - width;
        let left = (pill.x + (pill_width - width) / 2).min(last).max(first);
        let below = pill.y.saturating_add_unsigned(pill.height);
        let top = match edge {
            Edge::Bottom => pill.y - pixels(GAP) - pixels(size.height),
            Edge::Top => below + pixels(GAP),
        };
        let body = Bounds {
            x: left - pixels(MARGIN),
            y: top - pixels(MARGIN),
            width: to_pixels(size.width + 2.0 * MARGIN, scale),
            height: to_pixels(size.height + 2.0 * MARGIN, scale),
        };
        Self {
            body,
            edge,
            size,
            source: to_dip(pill.x + pill_width / 2 - body.x, scale),
            pill: None,
        }
    }

    /// The panel in its window.
    pub const fn area(&self) -> Rect {
        Rect::new(MARGIN, MARGIN, self.size.width, self.size.height)
    }

    /// The panel is its pill grown large, which it hides.
    pub const fn covers_pill(&self) -> bool {
        self.pill.is_some()
    }

    /// The margins over the bar, where the other pills keep the pointer.
    pub fn holes(&self) -> Vec<Rect> {
        let area = self.area();
        let Some(pill) = self.pill else {
            return Vec::new();
        };
        let (top, height) = match self.edge {
            Edge::Bottom => (pill.y, pill.height + MARGIN),
            Edge::Top => (0.0, pill.bottom()),
        };
        vec![
            Rect::new(0.0, top, area.x, height),
            Rect::new(area.right(), top, MARGIN, height),
        ]
    }

    /// What the panel is on its way from the pill, with these corners once open.
    pub fn shape(&self, progress: f64, radius: f32) -> Shape {
        let area = self.area();
        let Some(pill) = self.pill else {
            return Shape {
                area,
                radius,
                sink: 0.0,
                opacity: 1.0,
            };
        };
        let progress = to_single(progress).max(0.0);
        let on_way = |from: f32, to: f32| (to - from).mul_add(progress, from);
        let (left, top) = (on_way(pill.x, area.x), on_way(pill.y, area.y));
        let right = on_way(pill.right(), area.right());
        let bottom = on_way(pill.bottom(), area.bottom());
        let sink = RISE * (1.0 - progress);
        Shape {
            area: Rect::new(left, top, right - left, bottom - top),
            radius: on_way(PILL_RADIUS, radius).max(0.0),
            sink: match self.edge {
                Edge::Bottom => sink,
                Edge::Top => -sink,
            },
            opacity: ((progress - CONTENT_START) * CONTENT_FADE).clamp(0.0, 1.0),
        }
    }

    /// How the panel comes out of its pill: 0 is closed, 1 open. A bounce goes a little past 1.
    pub fn pose(&self, progress: f64) -> Pose {
        if self.covers_pill() {
            return Pose {
                scale: 1.0,
                anchor: (0.0, 0.0),
                opacity: 1.0,
                shift: 0.0,
            };
        }
        let progress = to_single(progress).max(0.0);
        let area = self.area();
        let side = match self.edge {
            Edge::Bottom => area.bottom(),
            Edge::Top => area.y,
        };
        Pose {
            scale: SMALLEST + (1.0 - SMALLEST) * progress,
            anchor: (self.source, side),
            opacity: (progress * FADE).min(1.0),
            shift: 0.0,
        }
    }
}

/// Progress needs far less precision than `f32` offers.
pub fn to_single(value: f64) -> f32 {
    const STEPS: f64 = 10_000.0;
    let (mut low, mut high) = (0, i16::MAX);
    // The size alone: half-way between two negative numbers is rounded up, and the search would never end.
    let wanted = value.abs() * STEPS;
    while low < high {
        let middle = low.midpoint(high);
        if f64::from(middle) < wanted {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    let size = f32::from(low) / 10_000.0;
    if value < 0.0 { -size } else { size }
}

#[cfg(test)]
mod tests {
    use ledge_win::monitors::MonitorRole;

    use super::*;

    const SIZE: PanelSize = PanelSize {
        width: 300.0,
        height: 200.0,
    };

    fn screen() -> Monitor {
        Monitor {
            name: String::new(),
            role: MonitorRole::Primary,
            bounds: Bounds {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            scale: 1.0,
        }
    }

    fn placement(edge: Edge, top: i32) -> Placement {
        enlarged_placement(edge, top, (SIZE, TextScale::USUAL)).0
    }

    /// With the scale that the panel gets.
    fn enlarged_placement(
        edge: Edge,
        top: i32,
        (size, wanted): (PanelSize, TextScale),
    ) -> (Placement, f32) {
        let monitor = screen();
        let pill = Bounds {
            x: 900,
            y: top,
            width: 100,
            height: 40,
        };
        let monitor = enlarged((pill, edge), &monitor, size, wanted);
        let placement = Placement::beside(pill, edge, &monitor, size);
        (placement, monitor.scale)
    }

    #[test]
    fn a_value_keeps_its_sign_and_its_first_decimals() {
        for (value, expected) in [(0.0, 0.0), (1.02, 1.02), (-0.003, -0.003), (-9.0, -3.2767)] {
            assert!((to_single(value) - expected).abs() < 0.0002, "{value}");
        }
        assert_eq!(to_single(f64::NAN), 0.0);
    }

    #[test]
    fn a_panel_comes_out_of_the_pill_whatever_the_side_of_the_bar() {
        let above = placement(Edge::Bottom, 1034);
        assert_eq!((above.body.y, above.body.height), (784, 280));
        assert_eq!(above.pose(0.0).anchor, (190.0, 240.0));
        let below = placement(Edge::Top, 6);
        assert_eq!((below.body.y, below.body.height), (16, 280));
        assert_eq!(below.pose(0.0).anchor, (190.0, 40.0));
    }

    #[test]
    fn a_pill_turns_into_its_panel_on_the_line_of_the_bar() {
        let monitor = screen();
        for (edge, y) in [(Edge::Bottom, 1028), (Edge::Top, 8)] {
            let pill = Bounds {
                x: 900,
                y,
                width: 100,
                height: 44,
            };
            let panel = Placement::over(pill, edge, &monitor, SIZE);
            let closed = panel.shape(0.0, 18.0);
            let open = panel.shape(1.0, 18.0);
            assert_eq!((closed.radius, closed.opacity), (PILL_RADIUS, 0.0));
            assert_eq!((closed.area.width, closed.area.height), (100.0, 44.0));
            assert_eq!(
                (open.area, open.radius, open.opacity),
                (panel.area(), 18.0, 1.0)
            );
            assert_eq!(open.sink, 0.0);
            match edge {
                Edge::Bottom => assert_eq!(closed.area.bottom(), open.area.bottom()),
                Edge::Top => assert_eq!(closed.area.y, open.area.y),
            }
            assert!(
                panel
                    .holes()
                    .iter()
                    .all(|hole| hole.right() <= MARGIN || hole.x >= open.area.right())
            );
        }
    }

    #[test]
    fn a_panel_is_invisible_when_closed_and_has_its_size_when_open() {
        let placement = placement(Edge::Bottom, 1034);
        assert_eq!(placement.pose(0.0).opacity, 0.0);
        let open = placement.pose(1.0);
        assert_eq!((open.opacity, open.scale), (1.0, 1.0));
        assert!(placement.pose(1.05).scale > 1.0);
    }

    #[test]
    fn a_panel_with_large_texts_stays_on_the_screen() {
        for height in [200.0, 500.0, 900.0] {
            let size = PanelSize {
                width: 400.0,
                height,
            };
            let wanted = (size, TextScale(2.25));
            let (above, scale) = enlarged_placement(Edge::Bottom, 1034, wanted);
            let margin = to_pixels(MARGIN, scale);
            assert!(above.body.y.saturating_add_unsigned(margin) >= 0);
            let (below, zoom) = enlarged_placement(Edge::Top, 6, wanted);
            assert!(scale > 1.0 && zoom > 1.0);
            let bottom = below
                .body
                .y
                .saturating_add_unsigned(to_pixels(height, zoom));
            assert!(bottom <= 1080);
        }
    }
}
