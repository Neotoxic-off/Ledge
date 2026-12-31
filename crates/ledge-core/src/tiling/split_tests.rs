use proptest::prelude::*;

use super::*;
use crate::geometry::Rect;

const WIDE: Rect = Rect::new(0, 0, 1000, 500);
const TALL: Rect = Rect::new(-500, 0, 500, 1000);
const LEAST: (i32, i32) = (100, 60);

fn room(layout: Layout, count: usize, area: Rect) -> Room {
    Room {
        layout,
        count,
        area,
        mains: 1,
        gaps: Gaps::even(Gap(10)),
    }
}

/// Moves the right (or left) and bottom (or top) borders of a window by the distances given.
fn pulled(window: Rect, sides: (bool, bool), (across, down): (i32, i32)) -> Rect {
    let mut now = window;
    if sides.0 {
        now.width += across;
    } else {
        now.x += across;
        now.width -= across;
    }
    if sides.1 {
        now.height += down;
    } else {
        now.y += down;
        now.height -= down;
    }
    now
}

/// The windows after the bottom right corner of one was pulled.
fn after_pull(room: Room, window: usize, distance: (i32, i32)) -> Option<Vec<Rect>> {
    let before = *room.windows(&Splits::default()).get(window)?;
    let pull = Pull {
        window,
        before,
        now: pulled(before, (true, true), distance),
    };
    let splits = room.pull(&Splits::default(), &pull, &vec![LEAST; room.count])?;
    Some(room.windows(&splits))
}

#[test]
fn the_neighbour_follows_the_border_and_keeps_the_gap() {
    let expected = [Rect::new(10, 10, 585, 480), Rect::new(605, 10, 385, 480)];
    let columns = after_pull(room(Layout::Columns, 2, WIDE), 0, (100, 0));
    assert_eq!(columns.as_deref(), Some(expected.as_slice()));
}

#[test]
fn a_whole_stack_follows_the_main_window() {
    let expected = [
        Rect::new(10, 10, 535, 480),
        Rect::new(555, 10, 435, 235),
        Rect::new(555, 255, 435, 235),
    ];
    let windows = after_pull(room(Layout::MainStack, 3, WIDE), 0, (50, 0));
    assert_eq!(windows.as_deref(), Some(expected.as_slice()));
}

#[test]
fn a_corner_of_a_grid_moves_every_window_on_its_two_lines() {
    let expected = [
        Rect::new(10, 10, 535, 255),
        Rect::new(555, 10, 435, 255),
        Rect::new(10, 275, 535, 215),
        Rect::new(555, 275, 435, 215),
    ];
    let windows = after_pull(room(Layout::Grid, 4, WIDE), 0, (50, 20));
    assert_eq!(windows.as_deref(), Some(expected.as_slice()));
}

#[test]
fn rows_of_a_grid_that_are_not_in_line_move_alone() {
    let room = room(Layout::Grid, 5, WIDE);
    let before = room.windows(&Splits::default());
    let after = after_pull(room, 0, (50, 0)).unwrap_or_default();
    assert_eq!(after[0].width, before[0].width + 50);
    assert_eq!(after[2..], before[2..]);
}

#[test]
fn the_stacks_around_the_centre_move_alone() {
    let room = room(Layout::Centre, 5, WIDE);
    let before = room.windows(&Splits::default());
    let after = after_pull(room, 1, (0, 40)).unwrap_or_default();
    assert_eq!(after[1].height, before[1].height + 40);
    assert_eq!(after[2].height, before[2].height - 40);
    assert_eq!(
        [after[0], after[3], after[4]],
        [before[0], before[3], before[4]]
    );
}

#[test]
fn the_left_border_of_the_centre_moves_the_stack_before_it() {
    let room = room(Layout::Centre, 3, WIDE);
    let before = room.windows(&Splits::default());
    let now = pulled(before[0], (false, true), (-60, 0));
    let pull = Pull {
        window: 0,
        before: before[0],
        now,
    };
    let splits = room.pull(&Splits::default(), &pull, &[LEAST; 3]);
    let after = splits
        .map(|splits| room.windows(&splits))
        .unwrap_or_default();
    assert_eq!(after[0], now);
    assert_eq!(after[1], before[1]);
    assert_eq!(after[2].right(), now.x - 10);
}

#[test]
fn a_portrait_screen_splits_from_top_to_bottom() {
    let expected = [
        Rect::new(-490, 10, 480, 585),
        Rect::new(-490, 605, 480, 385),
    ];
    for layout in [
        Layout::Rows,
        Layout::MainStack,
        Layout::Grid,
        Layout::Centre,
    ] {
        let windows = after_pull(room(layout, 2, TALL), 0, (0, 100));
        assert_eq!(windows.as_deref(), Some(expected.as_slice()), "{layout:?}");
    }
}

#[test]
fn the_side_of_the_screen_has_no_split() {
    assert_eq!(
        after_pull(room(Layout::Columns, 2, WIDE), 1, (-50, 0)),
        None
    );
    assert_eq!(
        after_pull(room(Layout::Columns, 2, WIDE), 0, (0, -50)),
        None
    );
    assert_eq!(
        after_pull(room(Layout::Columns, 1, WIDE), 0, (-50, -50)),
        None
    );
    assert_eq!(after_pull(room(Layout::Columns, 2, WIDE), 5, (50, 0)), None);
}

#[test]
fn the_largest_limit_of_a_stack_stops_the_split() {
    let room = room(Layout::MainStack, 3, WIDE);
    let before = room.windows(&Splits::default());
    let pull = Pull {
        window: 0,
        before: before[0],
        now: pulled(before[0], (true, true), (900, 0)),
    };
    let least = [LEAST, LEAST, (300, 60)];
    let splits = room.pull(&Splits::default(), &pull, &least);
    let after = splits
        .map(|splits| room.windows(&splits))
        .unwrap_or_default();
    assert_eq!([after[1].width, after[2].width], [300, 300]);
}

#[test]
fn windows_too_small_for_their_limit_do_not_jump() {
    let room = room(Layout::Columns, 6, Rect::new(0, 0, 400, 300));
    let before = room.windows(&Splits::default());
    assert!(before[0].width < LEAST.0);
    let after = after_pull(room, 0, (5, 0));
    assert_eq!(after, Some(before));
}

/// The shares 60, 20 and 20 of three columns.
fn uneven(room: Room) -> Splits {
    let before = room.windows(&Splits::default());
    let mut splits = Splits::default();
    splits.set(splits::Line::Groups, vec![576, 192, 192]);
    assert_ne!(room.windows(&splits), before);
    splits
}

#[test]
fn closing_a_column_keeps_the_others_in_proportion() {
    let three = room(Layout::Columns, 3, WIDE);
    let mut splits = uneven(three);
    three.close(&mut splits, 1);
    let widths = |count, shares: &Splits| -> Vec<i32> {
        let windows = room(Layout::Columns, count, WIDE).windows(shares);
        windows.iter().map(|window| window.width).collect()
    };
    assert_eq!(widths(2, &splits), [727, 243]);
    // A window that opens later gets an average share.
    assert_eq!(widths(3, &splits), [480, 160, 320]);
}

#[test]
fn closing_a_window_keeps_the_main_split() {
    for (closed, layout) in [
        (0, Layout::MainStack),
        (2, Layout::Centre),
        (3, Layout::Grid),
    ] {
        let four = room(layout, 4, WIDE);
        let mut splits = Splits::default();
        splits.set(splits::Line::Groups, vec![3, 1, 1]);
        four.close(&mut splits, closed);
        let left = room(layout, 3, WIDE);
        let long = |window: &Rect| match layout {
            Layout::Grid => window.height,
            _ => window.width,
        };
        let windows = left.windows(&splits);
        assert!(long(&windows[0]) > 2 * long(&windows[2]), "{layout:?}");
    }
}

#[test]
fn closing_a_window_of_the_stack_forgets_its_height_only() {
    let four = room(Layout::MainStack, 4, WIDE);
    let mut splits = Splits::default();
    splits.set(splits::Line::Stack(1), vec![300, 100, 60]);
    four.close(&mut splits, 0);
    let heights: Vec<i32> = room(Layout::MainStack, 3, WIDE)
        .windows(&splits)
        .iter()
        .map(|window| window.height)
        .collect();
    assert_eq!(heights, [480, 293, 177]);
}

#[test]
fn a_pulled_border_is_not_a_drag() {
    let start = Rect::new(100, 100, 400, 300);
    let cases = [
        (start, false),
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

fn overlap(windows: &[Rect]) -> bool {
    let after = |index: usize| &windows[index + 1..];
    let meets = |(index, window): (usize, &Rect)| {
        after(index).iter().any(|other| window.intersects(*other))
    };
    windows.iter().enumerate().any(meets)
}

#[test]
fn the_main_area_takes_more_windows() {
    let heights = |layout, mains| -> Vec<i32> {
        let room = Room {
            mains,
            ..room(layout, 4, WIDE)
        };
        let windows = room.windows(&Splits::default());
        windows.iter().map(|window| window.height).collect()
    };
    assert_eq!(heights(Layout::MainStack, 2), [235; 4]);
    assert_eq!(heights(Layout::MainStack, 1), [480, 153, 153, 154]);
    assert_eq!(heights(Layout::Centre, 2), [235, 235, 480, 480]);
    assert_eq!(heights(Layout::WideMain, 9), [112, 113, 112, 113]);
}

#[test]
fn a_main_window_that_leaves_is_replaced_by_the_stack() {
    let four = Room {
        mains: 2,
        ..room(Layout::MainStack, 4, WIDE)
    };
    let mut splits = Splits::default();
    splits.set(splits::Line::Stack(0), vec![300, 100]);
    splits.set(splits::Line::Stack(1), vec![300, 100]);
    four.close(&mut splits, 0);
    let windows = Room { count: 3, ..four }.windows(&splits);
    assert_eq!(windows[2].height, 480);
    assert!(windows[0].height > 2 * windows[1].height);
}

/// The layouts that show every window.
fn apart() -> Vec<Layout> {
    let all = Layout::ALL.iter().copied();
    all.filter(|layout| layout.keeps_apart()).collect()
}

proptest! {
    #[test]
    fn a_pull_keeps_the_layout_whole(
        layout in prop::sample::select(apart()),
        (count, tile) in (1_usize..=6).prop_flat_map(|count| (Just(count), 0..count)),
        area in prop::sample::select(vec![Rect::new(0, 0, 1920, 1040), Rect::new(-1080, -300, 1080, 1880)]),
        gap in prop::sample::select(vec![0, 8, 48]),
        (sides, distance) in (any::<(bool, bool)>(), (-3000..3000, -3000..3000)),
    ) {
        let room = Room { layout, count, mains: 1, area, gaps: Gaps::even(Gap(gap)) };
        let start = room.windows(&Splits::default());
        let pull = Pull { window: tile, before: start[tile], now: pulled(start[tile], sides, distance) };
        let least = vec![LEAST; count];
        let splits = room.pull(&Splits::default(), &pull, &least).unwrap_or_default();
        let windows = room.windows(&splits);

        prop_assert_eq!(windows.len(), count);
        prop_assert!(windows.iter().all(|window| area.contains(*window)));
        prop_assert!(!overlap(&windows));
        prop_assert!(windows.iter().all(|window| window.width >= LEAST.0 && window.height >= LEAST.1));
        // The room taken by the gaps does not change, so none of them did.
        let first_and_last = |places: &[Rect]| (
            places.iter().map(|window| window.x).min(),
            places.iter().map(|window| window.right()).max(),
            places.iter().map(|window| window.bottom()).max(),
        );
        prop_assert_eq!(first_and_last(&windows), first_and_last(&start));

        // The pulled window ends where the split is: pulling it there again changes nothing.
        let again = Pull { now: windows[tile], ..pull };
        // In the spiral, the cuts after the border move the other side of the window too.
        if layout != Layout::Dwindle {
            let same = room.pull(&Splits::default(), &again, &least).unwrap_or_default();
            prop_assert_eq!(room.windows(&same), windows);
        }
    }

    #[test]
    fn any_tree_keeps_the_windows_apart(steps in prop::collection::vec((0_usize..4, 0_usize..7), 0..20)) {
        let mut room = room(Layout::Dwindle, 1, WIDE);
        let mut splits = Splits::default();
        for (step, window) in steps {
            let window = window % room.count;
            match step {
                0 if room.count < 7 => {
                    room.open(&mut splits, window, Direction::Up);
                    room.count += 1;
                }
                1 if room.count > 1 => {
                    room.close(&mut splits, window);
                    room.count -= 1;
                }
                2 => splits = room.turn(&splits, window).unwrap_or(splits),
                _ => splits = room.nudge(&splits, window, (Direction::Left, 90), &[]).unwrap_or(splits),
            }
            let windows = room.windows(&splits);
            prop_assert_eq!(windows.len(), room.count);
            prop_assert!(windows.iter().all(|place| WIDE.contains(*place)));
            prop_assert!(!overlap(&windows));
        }
    }
}
