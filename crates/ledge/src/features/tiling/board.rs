//! The windows of one screen that share it.

use ledge_core::{
    geometry::Rect,
    identity::AppId,
    tiling::{Gap, Layout},
};
use ledge_win::{
    canvas::whole_pixels,
    process::Elevation,
    windows_list::{self, Sizing, WindowId, WindowInfo, WindowState},
};

use super::mover::Move;
use crate::features::placement::{Display, icon_source, title_of, to_rect};

/// A window that shares a screen, with the place it had before.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub window: WindowId,
    /// Gives the icon.
    pub app: Option<AppId>,
    before: Rect,
    state: WindowState,
}

impl Tile {
    /// The move that undoes the sharing.
    pub fn way_back(&self) -> Move {
        Move {
            window: self.window,
            place: self.before,
            state: self.state,
        }
    }
}

/// A place on the screen where a window can be dropped.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zone {
    pub area: Rect,
    pub scale: f32,
}

/// The windows of a screen that can share it, and why the others cannot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Candidates {
    pub tiles: Vec<Tile>,
    pub left_alone: Vec<String>,
}

impl Candidates {
    /// Reads the windows that are open on a screen, from front to back.
    pub fn on(display: &Display) -> Self {
        let windows = windows_list::list().unwrap_or_else(|error| {
            eprintln!("ledge: cannot list the open windows: {error}");
            Vec::new()
        });
        let mut candidates = Self::default();
        let is_here = |window: &&WindowInfo| {
            window.monitor.as_ref() == Some(&display.screen.monitor.0)
                && window.state != WindowState::Minimised
        };
        for window in windows.iter().filter(is_here) {
            match obstacle(window) {
                Some(reason) => candidates
                    .left_alone
                    .push(format!("{} {reason}", title_of(window))),
                None => candidates.tiles.extend(tile(window)),
            }
        }
        candidates
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    pub display: Display,
    pub layout: Layout,
    /// In the order of the zones.
    pub tiles: Vec<Tile>,
    pub left_alone: Vec<String>,
}

impl Board {
    /// The windows that already shared the screen keep their order and their former place.
    pub fn new(
        display: Display,
        layout: Option<Layout>,
        candidates: Candidates,
        previous: Option<Self>,
    ) -> Self {
        let known = previous.as_ref().map(|board| board.layout);
        let preferred = Layout::preferred(display.screen.work_area);
        let tiles = previous.map_or_else(Vec::new, |board| board.tiles);
        Self {
            layout: layout.or(known).unwrap_or(preferred),
            tiles: merge(tiles, candidates.tiles, |tile| tile.window),
            left_alone: candidates.left_alone,
            display,
        }
    }

    pub fn zones(&self, gap: Gap) -> Vec<Rect> {
        let area = self.display.screen.work_area;
        self.layout
            .arrange(self.tiles.len(), area, scaled(gap, self.display.scale))
    }
}

/// The gap in real pixels. A setting out of range is brought back.
pub fn scaled(gap: Gap, scale: f32) -> Gap {
    let dips = i16::try_from(gap.0.clamp(0, Gap::MAX.0)).map_or(0.0, f32::from);
    Gap(i32::try_from(whole_pixels(dips * scale)).unwrap_or(0))
}

/// Finds a window: the position of its board, then its position there.
pub fn find(boards: &[Board], window: WindowId) -> Option<(usize, usize)> {
    boards.iter().enumerate().find_map(|(index, board)| {
        let tile = board.tiles.iter().position(|tile| tile.window == window)?;
        Some((index, tile))
    })
}

pub fn zone_at(zones: &[Rect], (x, y): (i32, i32)) -> Option<usize> {
    let pointer = Rect::new(x, y, 1, 1);
    zones.iter().position(|zone| zone.contains(pointer))
}

/// True when the user pulled a border: one side of the window stayed in place, the other did not.
pub const fn is_resize(before: Rect, now: Rect) -> bool {
    let across = (before.x == now.x) != (before.right() == now.right());
    let down = (before.y == now.y) != (before.bottom() == now.bottom());
    across || down
}

/// Keeps the known items that are still present, in their order, then adds the new ones.
fn merge<T, K: PartialEq>(known: Vec<T>, present: Vec<T>, key: impl Fn(&T) -> K) -> Vec<T> {
    let mut kept: Vec<T> = known
        .into_iter()
        .filter(|item| present.iter().any(|other| key(other) == key(item)))
        .collect();
    for item in present {
        if kept.iter().all(|other| key(other) != key(&item)) {
            kept.push(item);
        }
    }
    kept
}

fn obstacle(window: &WindowInfo) -> Option<&'static str> {
    if window.elevation == Elevation::Elevated {
        return Some("runs as administrator");
    }
    (windows_list::sizing(window.id) == Sizing::Fixed).then_some("has a fixed size")
}

/// `None` when the window closed meanwhile.
fn tile(window: &WindowInfo) -> Option<Tile> {
    Some(Tile {
        window: window.id,
        app: icon_source(window),
        before: to_rect(windows_list::normal_bounds(window.id).ok()?),
        state: window.state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_windows_keep_their_order_and_new_ones_follow() {
        let known = vec![(1, "old"), (2, "old"), (3, "old")];
        let present = vec![(4, "new"), (3, "new"), (1, "new")];
        let merged = merge(known, present, |item| item.0);
        assert_eq!(merged, [(1, "old"), (3, "old"), (4, "new")]);
    }

    #[test]
    fn a_pulled_border_is_not_a_drag() {
        let start = Rect::new(100, 100, 400, 300);
        let cases = [
            (Rect::new(150, 100, 400, 300), false),
            (Rect::new(150, 180, 400, 300), false),
            (Rect::new(150, 180, 600, 450), false),
            (Rect::new(100, 100, 450, 300), true),
            (Rect::new(50, 100, 450, 300), true),
            (Rect::new(100, 100, 450, 350), true),
        ];
        for (now, expected) in cases {
            assert_eq!(is_resize(start, now), expected, "{now:?}");
        }
    }

    #[test]
    fn the_pointer_finds_its_zone() {
        let zones = [Rect::new(0, 0, 10, 10), Rect::new(12, 0, 10, 10)];
        let found = [(0, 0), (9, 9), (10, 5), (12, 5), (22, 5)].map(|at| zone_at(&zones, at));
        assert_eq!(found, [Some(0), Some(0), None, Some(1), None]);
    }

    #[test]
    fn the_gap_follows_the_scale_and_stays_in_range() {
        let gaps = [(8, 1.0), (8, 1.5), (-3, 1.0), (4000, 1.0)];
        let scaled = gaps.map(|(gap, scale)| scaled(Gap(gap), scale).0);
        assert_eq!(scaled, [8, 12, 0, 48]);
    }
}
