//! The windows of one screen that share it.

use std::mem;

use ledge_core::{
    geometry::Rect,
    identity::AppId,
    tiling::{Direction, Gap, Gaps, Layout, Room, Splits, Tabs},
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
    pub title: String,
    /// Gives the icon.
    pub app: Option<AppId>,
    pub before: Rect,
    pub state: WindowState,
}

impl Tile {
    pub const fn go_to(&self, place: Rect) -> Move {
        Move {
            window: self.window,
            place,
            state: WindowState::Normal,
        }
    }

    /// The move that undoes the sharing.
    pub fn way_back(&self) -> Move {
        Move {
            window: self.window,
            place: self.before,
            state: self.state,
        }
    }
}

/// The windows that share one zone: one, or a group of which one is shown.
pub type Place = Tabs<Tile>;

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
    /// Those of a screen among all the open windows, from front to back. The windows that already share it, `known`,
    /// stay whatever they do: a video in full screen comes back to its place.
    pub fn among(windows: &[WindowInfo], display: &Display, known: &[WindowId]) -> Self {
        let mut candidates = Self::default();
        let is_here = |window: &&WindowInfo| {
            window.monitor.as_ref() == Some(&display.screen.monitor.0)
                && window.state != WindowState::Minimised
        };
        for window in windows.iter().filter(is_here) {
            match obstacle(window).filter(|_| !known.contains(&window.id)) {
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
    /// How many windows the main area holds, in the layouts that have one.
    pub mains: usize,
    /// In the order of the zones.
    pub places: Vec<Place>,
    /// What the user changed of the shares of the layout.
    pub splits: Splits,
    pub left_alone: Vec<String>,
    /// The windows that find no room: they lie over the others until one leaves.
    pub crowded: Vec<WindowId>,
    /// Every window that shared the screen, in order, with those of its group. One that was minimised finds its place
    /// again.
    seats: Vec<Vec<WindowId>>,
    /// The windows already brought back to their place since the board was made.
    pub corrected: Vec<WindowId>,
    /// The next window opens on this side of that one.
    pub chosen_side: Option<(WindowId, Direction)>,
}

impl Board {
    /// The windows that already shared the screen keep their order and their former place. Choosing a layout gives its
    /// own shares back.
    pub fn new(
        display: Display,
        layout: Option<Layout>,
        candidates: Candidates,
        previous: Option<Self>,
    ) -> Self {
        let mut board = Self {
            display,
            layout: layout.unwrap_or(Layout::START),
            mains: 1,
            places: Vec::new(),
            splits: Splits::default(),
            left_alone: candidates.left_alone,
            crowded: Vec::new(),
            seats: Vec::new(),
            corrected: Vec::new(),
            chosen_side: None,
        };
        let Some(mut former) = previous else {
            let tiles = candidates.tiles;
            let zones = board.room_for(tiles.len()).windows(&board.splits);
            let ordered = nearest(tiles, &zones, |tile| tile.before);
            board.places = ordered.into_iter().map(Place::one).collect();
            return board;
        };
        let front = windows_of(&candidates.tiles);
        // The groups of now count first, even for the windows that have just been minimised.
        let seats = reseat(mem::take(&mut former.seats), seats_of(&former.places));
        former.retain(|tile| front.contains(&tile.window));
        board.seats = reseat(seats, seats_of(&former.places));
        former.seat_newcomers(&mut board.seats, &front);
        if layout.is_none() {
            board.layout = former.layout;
            board.splits = former.splits;
        }
        board.mains = former.mains;
        board.chosen_side = former.chosen_side;
        let known = former.places.into_iter().flat_map(Place::into_items);
        board.places = seated(&board.seats, known.chain(candidates.tiles).collect());
        board.show_front(&front);
        board
    }

    /// Gives a seat to the windows that have none: the first one goes where the user chose, the others at the end.
    fn seat_newcomers(&mut self, seats: &mut Vec<Vec<WindowId>>, present: &[WindowId]) {
        let is_new = |window: &&WindowId| seats.iter().all(|seat| !seat.contains(window));
        let newcomers: Vec<WindowId> = present.iter().filter(is_new).copied().collect();
        for window in newcomers {
            let beside = self.chosen_side.take().and_then(|(anchor, side)| {
                let seat = seats.iter().position(|seat| seat.contains(&anchor))?;
                let place = self.place_of(anchor)?;
                let opened = self.room_for(self.places.len());
                let after = opened.open(&mut self.splits, place, side) - place;
                Some(seat + after)
            });
            seats.insert(beside.unwrap_or(seats.len()), vec![window]);
        }
    }

    /// True when these are its windows, in any order.
    pub fn holds(&self, candidates: &Candidates) -> bool {
        let is_known = |tile: &Tile| {
            self.crowded.contains(&tile.window) || self.place_of(tile.window).is_some()
        };
        self.window_count() + self.crowded.len() == candidates.tiles.len()
            && candidates.tiles.iter().all(is_known)
    }

    /// All its windows, those behind the others of their group too.
    pub fn tiles(&self) -> impl Iterator<Item = &Tile> {
        self.places.iter().flat_map(Place::items)
    }

    pub fn window_count(&self) -> usize {
        self.tiles().count()
    }

    pub fn place_of(&self, window: WindowId) -> Option<usize> {
        let is_here = |tile: &Tile| tile.window == window;
        self.places
            .iter()
            .position(|place| place.items().iter().any(is_here))
    }

    pub fn room(&self, gaps: Gaps) -> Room {
        Room {
            gaps: Gaps {
                inner: scaled(gaps.inner, self.display.scale),
                outer: scaled(gaps.outer, self.display.scale),
            },
            ..self.room_for(self.places.len())
        }
    }

    fn room_for(&self, count: usize) -> Room {
        Room {
            layout: self.layout,
            count,
            mains: self.mains,
            area: self.display.screen.work_area,
            gaps: Gaps::default(),
        }
    }

    /// Takes a place out. The others keep their sizes in proportion at the next arrangement.
    pub fn remove(&mut self, index: usize) -> Place {
        self.room(Gaps::default()).close(&mut self.splits, index);
        self.places.remove(index)
    }

    /// Puts a place on one side of another one.
    pub fn insert_beside(&mut self, index: usize, side: Direction, place: Place) {
        let room = self.room(Gaps::default());
        let position = room.open(&mut self.splits, index, side);
        self.places.insert(position, place);
    }

    /// Takes a window out. Its place stays while it holds others.
    pub fn take_out(&mut self, window: WindowId) -> Option<Tile> {
        let index = self.place_of(window)?;
        self.keep(index, |tile| tile.window != window).pop()
    }

    pub fn retain(&mut self, is_kept: impl Fn(&Tile) -> bool) {
        for index in (0..self.places.len()).rev() {
            self.keep(index, &is_kept);
        }
    }

    /// Returns the windows of a place that are not kept.
    fn keep(&mut self, index: usize, is_kept: impl Fn(&Tile) -> bool) -> Vec<Tile> {
        let (left, gone) = self.places[index].clone().without(|tile| !is_kept(tile));
        match left {
            Some(left) => self.places[index] = left,
            None => {
                self.remove(index);
            }
        }
        gone
    }

    /// Each group shows its window that is in front of the others. `windows` goes from front to back.
    pub fn show_front(&mut self, windows: &[WindowId]) {
        for place in self.places.iter_mut().filter(|place| place.is_group()) {
            let is_in = |window: &&WindowId| place.items().iter().any(|t| t.window == **window);
            if let Some(front) = windows.iter().find(is_in) {
                place.show(|tile| tile.window == *front);
            }
        }
    }

    /// The windows of a place join those of another one.
    pub fn group(&mut self, from: usize, to: usize) {
        let place = self.remove(from);
        self.places[to - usize::from(from < to)].join(place);
    }

    /// Gives a window of a group its own place, on one side of the group. `None` when it is alone.
    pub fn leave_group(&mut self, window: WindowId, side: Direction) -> Option<()> {
        let index = self.place_of(window)?;
        if !self.places[index].is_group() {
            return None;
        }
        let tile = self.take_out(window)?;
        self.insert_beside(index, side, Place::one(tile));
        Some(())
    }

    /// Gives each window of a group its own place, in the order of the tabs.
    pub fn dissolve(&mut self, index: usize, side: Direction) -> Option<()> {
        let mates = windows_of(self.places[index].items());
        let (_, others) = mates.split_first()?;
        for window in others.iter().rev() {
            self.leave_group(*window, side)?;
        }
        (!others.is_empty()).then_some(())
    }

    /// The titles as they are now.
    pub fn rename(&mut self, windows: &[WindowInfo]) {
        for tile in self.places.iter_mut().flat_map(Tabs::items_mut) {
            if let Some(window) = windows.iter().find(|window| window.id == tile.window) {
                tile.title = title_of(window);
            }
        }
    }
}

/// The gap in real pixels. A setting out of range is brought back.
pub fn scaled(gap: Gap, scale: f32) -> Gap {
    Gap(pixels(gap.0.clamp(0, Gap::MAX.0), scale))
}

pub fn pixels(dips: i32, scale: f32) -> i32 {
    let dips = i16::try_from(dips).map_or(0.0, f32::from);
    i32::try_from(whole_pixels(dips * scale)).unwrap_or(0)
}

/// Finds a window: the position of its board, then of its place there.
pub fn find(boards: &[Board], window: WindowId) -> Option<(usize, usize)> {
    let mut numbered = boards.iter().enumerate();
    numbered.find_map(|(index, board)| Some((index, board.place_of(window)?)))
}

/// The zone under the pointer, except the `waiting` ones, which others cover.
pub fn zone_at(zones: &[Rect], waiting: &[usize], (x, y): (i32, i32)) -> Option<usize> {
    let pointer = Rect::new(x, y, 1, 1);
    let is_seen =
        |(index, zone): (usize, &Rect)| zone.contains(pointer) && !waiting.contains(&index);
    zones.iter().enumerate().position(is_seen)
}

fn windows_of(tiles: &[Tile]) -> Vec<WindowId> {
    tiles.iter().map(|tile| tile.window).collect()
}

fn seats_of(places: &[Place]) -> Vec<Vec<WindowId>> {
    let windows = places.iter().map(|place| windows_of(place.items()));
    windows.collect()
}

/// The seats once those of the `present` windows follow the order and the groups they have now. A window that is away
/// stays with its group, or keeps its own seat.
fn reseat<T: PartialEq + Copy>(seats: Vec<Vec<T>>, mut present: Vec<Vec<T>>) -> Vec<Vec<T>> {
    // `None` where the next present place goes.
    let mut kept = Vec::new();
    for seat in seats {
        let is_away = |item: &T| present.iter().all(|group| !group.contains(item));
        let away: Vec<T> = seat.iter().copied().filter(is_away).collect();
        let is_mate = |group: &&mut Vec<T>| group.iter().any(|item| seat.contains(item));
        match present.iter_mut().find(is_mate) {
            Some(group) => {
                group.extend(away);
                kept.push(None);
            }
            None => kept.push(Some(away)),
        }
    }
    let mut order = present.into_iter();
    let filled = kept
        .into_iter()
        .filter_map(|seat| seat.or_else(|| order.next()));
    let mut reseated: Vec<Vec<T>> = filled.collect();
    reseated.extend(order);
    reseated
}

/// The places of the seats that have a window, taken from `tiles`. The first tile of a window counts.
fn seated(seats: &[Vec<WindowId>], mut tiles: Vec<Tile>) -> Vec<Place> {
    let mut take = |window: &WindowId| {
        let index = tiles.iter().position(|tile| tile.window == *window)?;
        Some(tiles.remove(index))
    };
    let groups = seats
        .iter()
        .map(|seat| seat.iter().filter_map(&mut take).collect());
    groups.filter_map(Place::new).collect()
}

/// Gives each zone the item that is the nearest to it, so that windows move as little as possible.
fn nearest<T>(mut items: Vec<T>, zones: &[Rect], place: impl Fn(&T) -> Rect) -> Vec<T> {
    let centre = |rect: Rect| {
        let middle = |start: i32, length: i32| i64::from(start) * 2 + i64::from(length);
        (middle(rect.x, rect.width), middle(rect.y, rect.height))
    };
    let mut ordered = Vec::with_capacity(items.len());
    for zone in zones {
        let (x, y) = centre(*zone);
        let distance = |item: &T| {
            let (left, top) = centre(place(item));
            (left - x).abs().saturating_add((top - y).abs())
        };
        let closest = (0..items.len()).min_by_key(|index| distance(&items[*index]));
        ordered.extend(closest.map(|index| items.remove(index)));
    }
    ordered
}

fn obstacle(window: &WindowInfo) -> Option<&'static str> {
    if windows_list::is_topmost(window.id) {
        return Some("stays in front of the others");
    }
    if window.elevation == Elevation::Elevated {
        return Some("runs as administrator");
    }
    (windows_list::sizing(window.id) == Sizing::Fixed).then_some("has a fixed size")
}

/// `None` when the window closed meanwhile.
fn tile(window: &WindowInfo) -> Option<Tile> {
    Some(Tile {
        window: window.id,
        title: title_of(window),
        app: icon_source(window),
        before: to_rect(windows_list::normal_bounds(window.id).ok()?),
        state: window.state,
    })
}

#[cfg(test)]
mod tests {
    use ledge_core::{identity::MonitorId, spaces::Screen};
    use ledge_win::monitors::MonitorRole;

    use super::*;

    #[test]
    fn a_window_that_comes_back_finds_its_seat() {
        let alone = |items: &[u8]| items.iter().map(|item| vec![*item]).collect::<Vec<_>>();
        let seats = reseat(alone(&[1, 2, 3, 4]), alone(&[4, 1]));
        assert_eq!(seats, alone(&[4, 2, 3, 1]));
        assert_eq!(reseat(alone(&[1, 2]), Vec::new()), alone(&[1, 2]));
        assert_eq!(reseat(Vec::new(), alone(&[1, 2])), alone(&[1, 2]));
    }

    #[test]
    fn a_window_that_is_away_stays_in_its_group() {
        let seats = vec![vec![1, 2, 3], vec![4], vec![5]];
        // Window 2 was minimised, and window 5 joined the group.
        assert_eq!(
            reseat(seats, vec![vec![1, 3, 5], vec![4]]),
            [vec![1, 3, 5, 2], vec![4]]
        );
        // Window 3 left the group while 2 was minimised.
        let split = reseat(vec![vec![1, 2, 3]], vec![vec![1], vec![3]]);
        assert_eq!(split, [vec![1, 2], vec![3]]);
    }

    #[test]
    fn each_zone_takes_the_nearest_window() {
        let zones = [Rect::new(0, 0, 500, 600), Rect::new(500, 0, 500, 600)];
        let windows = vec![Rect::new(600, 50, 300, 300), Rect::new(10, 10, 300, 300)];
        let ordered = nearest(windows.clone(), &zones, |place| *place);
        assert_eq!(ordered, [windows[1], windows[0]]);
    }

    fn board(numbers: &[u32]) -> Board {
        let display = Display {
            screen: Screen {
                monitor: MonitorId("main".into()),
                work_area: Rect::new(0, 0, 1000, 600),
            },
            role: MonitorRole::Primary,
            scale: 1.0,
        };
        Board::new(display, None, candidates(numbers), None)
    }

    fn candidates(numbers: &[u32]) -> Candidates {
        let tile = |number: &u32| Tile {
            window: WindowId::from_number(*number),
            title: number.to_string(),
            app: None,
            before: Rect::default(),
            state: WindowState::Normal,
        };
        Candidates {
            tiles: numbers.iter().map(tile).collect(),
            left_alone: Vec::new(),
        }
    }

    /// The numbers of the windows of each place.
    fn shown(board: &Board) -> Vec<String> {
        let numbers = |place: &Place| {
            let titles = place.items().iter().map(|tile| tile.title.as_str());
            titles.collect::<String>()
        };
        board.places.iter().map(numbers).collect()
    }

    fn renewed(board: Board, present: &[u32]) -> Board {
        Board::new(
            board.display.clone(),
            None,
            candidates(present),
            Some(board),
        )
    }

    #[test]
    fn known_windows_keep_their_order_and_new_ones_follow() {
        assert_eq!(
            shown(&renewed(board(&[1, 2, 3]), &[4, 3, 1])),
            ["1", "3", "4"]
        );
    }

    #[test]
    fn a_window_opens_on_the_side_that_the_user_chose() {
        let mut board = board(&[1, 2, 3]);
        board.chosen_side = Some((WindowId::from_number(2), Direction::Left));
        let next = renewed(board, &[4, 1, 2, 3]);
        assert_eq!(shown(&next), ["1", "4", "2", "3"]);
        assert_eq!(next.chosen_side, None);
        assert_eq!(
            shown(&renewed(next, &[1, 2, 3, 4, 5])),
            ["1", "4", "2", "3", "5"]
        );
    }

    #[test]
    fn windows_join_and_leave_a_group() {
        let mut board = board(&[1, 2, 3]);
        board.group(0, 2);
        assert_eq!(shown(&board), ["2", "31"]);
        assert_eq!(board.places[1].shown().title, "1");
        // Window 1 is minimised, then comes back in front.
        let without = renewed(board, &[2, 3]);
        assert_eq!(shown(&without), ["2", "3"]);
        let mut back = renewed(without, &[1, 2, 3]);
        assert_eq!(shown(&back), ["2", "31"]);
        assert_eq!(back.places[1].shown().title, "1");
        assert_eq!(
            back.leave_group(WindowId::from_number(2), Direction::Right),
            None
        );
        assert_eq!(back.dissolve(1, Direction::Right), Some(()));
        assert_eq!(shown(&back), ["2", "3", "1"]);
        assert_eq!(back.dissolve(1, Direction::Right), None);
    }

    #[test]
    fn a_place_stays_while_it_holds_a_window() {
        let mut board = board(&[1, 2, 3]);
        board.group(1, 0);
        board.retain(|tile| tile.title != "2");
        assert_eq!(shown(&board), ["1", "3"]);
        assert!(board.take_out(WindowId::from_number(1)).is_some());
        assert_eq!(shown(&board), ["3"]);
    }

    #[test]
    fn the_pointer_finds_its_zone() {
        let zones = [Rect::new(0, 0, 10, 10), Rect::new(12, 0, 10, 10)];
        let found = [(0, 0), (9, 9), (10, 5), (12, 5), (22, 5)].map(|at| zone_at(&zones, &[], at));
        assert_eq!(found, [Some(0), Some(0), None, Some(1), None]);
        assert_eq!(zone_at(&[zones[0], zones[0]], &[0], (0, 0)), Some(1));
    }

    #[test]
    fn the_gap_follows_the_scale_and_stays_in_range() {
        let gaps = [(8, 1.0), (8, 1.5), (-3, 1.0), (4000, 1.0)];
        let scaled = gaps.map(|(gap, scale)| scaled(Gap(gap), scale).0);
        assert_eq!(scaled, [8, 12, 0, 48]);
    }
}
