//! Tests of the tiling.

use proptest::prelude::*;

use super::{neighbour::neighbour, *};
use crate::geometry::Rect;

const WIDE: Rect = Rect::new(0, 0, 1000, 500);
const TALL: Rect = Rect::new(-500, 0, 500, 1000);
const GAP: Gaps = Gaps::even(Gap(10));
/// Side of an area where each of the 40 windows of the property test can be seen.
const ROOMY: i32 = 40;

const LANDSCAPE: &[(Layout, usize, &[Rect])] = &[
    (
        Layout::Columns,
        2,
        &[Rect::new(10, 10, 485, 480), Rect::new(505, 10, 485, 480)],
    ),
    (
        Layout::Rows,
        2,
        &[Rect::new(10, 10, 980, 235), Rect::new(10, 255, 980, 235)],
    ),
    (
        Layout::MainStack,
        3,
        &[
            Rect::new(10, 10, 485, 480),
            Rect::new(505, 10, 485, 235),
            Rect::new(505, 255, 485, 235),
        ],
    ),
    (
        Layout::Grid,
        3,
        &[
            Rect::new(10, 10, 485, 235),
            Rect::new(505, 10, 485, 235),
            Rect::new(10, 255, 980, 235),
        ],
    ),
    (
        Layout::WideMain,
        2,
        &[Rect::new(10, 10, 650, 480), Rect::new(670, 10, 320, 480)],
    ),
    (
        Layout::Centre,
        4,
        &[
            Rect::new(257, 10, 485, 480),
            Rect::new(752, 10, 238, 235),
            Rect::new(752, 255, 238, 235),
            Rect::new(10, 10, 237, 480),
        ],
    ),
    (
        Layout::Centre,
        2,
        &[Rect::new(10, 10, 485, 480), Rect::new(505, 10, 485, 480)],
    ),
    (
        Layout::Monocle,
        2,
        &[Rect::new(10, 10, 980, 480), Rect::new(10, 10, 980, 480)],
    ),
    (
        Layout::Scroller,
        3,
        &[
            Rect::new(10, 10, 485, 480),
            Rect::new(505, 10, 485, 480),
            Rect::new(505, 10, 485, 480),
        ],
    ),
    (Layout::MainStack, 1, &[Rect::new(10, 10, 980, 480)]),
    (Layout::Grid, 0, &[]),
];

const PORTRAIT: &[(Layout, usize, &[Rect])] = &[
    (
        Layout::MainStack,
        3,
        &[
            Rect::new(-490, 10, 480, 485),
            Rect::new(-490, 505, 235, 485),
            Rect::new(-245, 505, 235, 485),
        ],
    ),
    (
        Layout::Grid,
        2,
        &[
            Rect::new(-490, 10, 480, 485),
            Rect::new(-490, 505, 480, 485),
        ],
    ),
];

#[test]
fn arrange_places_windows() {
    for (area, cases) in [(WIDE, LANDSCAPE), (TALL, PORTRAIT)] {
        for (layout, count, expected) in cases {
            let windows = layout.arrange(*count, area, GAP);
            assert_eq!(windows, *expected, "{layout:?} {count}");
        }
    }
}

#[test]
fn layouts_cycle_in_their_order() {
    let mut layout = Layout::START;
    for expected in Layout::ALL {
        assert_eq!(layout, *expected);
        layout = layout.next();
    }
    assert_eq!(layout, Layout::START);
}

#[test]
fn swap_checks_its_indexes() {
    let mut windows = ['a', 'b', 'c'];
    assert_eq!(swap(&mut windows, 0, 2), Swapped::Yes);
    assert_eq!(swap(&mut windows, 0, 3), Swapped::NoSuchWindow);
    assert_eq!(windows, ['c', 'b', 'a']);
}

#[test]
fn neighbour_follows_the_direction() {
    // Windows 0 1 2 on the first row, 3 and 4 on the second.
    let windows = Layout::Grid.arrange(5, WIDE, GAP);
    let cases = [
        (0, Direction::Right, Some(1)),
        (0, Direction::Left, None),
        (0, Direction::Up, None),
        (0, Direction::Down, Some(3)),
        (2, Direction::Down, Some(4)),
        (4, Direction::Left, Some(3)),
        (4, Direction::Up, Some(2)),
        (9, Direction::Up, None),
    ];
    for (from, direction, expected) in cases {
        let found = neighbour(&windows, from, direction);
        assert_eq!(found, expected, "{from} {direction:?}");
    }
}

#[test]
fn a_window_is_centred_in_its_zone() {
    let zone = Rect::new(100, 50, 400, 300);
    assert_eq!(centred(zone, (200, 100)), Rect::new(200, 150, 200, 100));
    assert_eq!(centred(zone, (900, 100)), Rect::new(100, 150, 400, 100));
    assert_eq!(half(zone, Direction::Left), Rect::new(100, 50, 200, 300));
    assert_eq!(half(zone, Direction::Down), Rect::new(100, 200, 400, 150));
}

#[test]
fn windows_that_cover_each_other_follow_their_order() {
    let room = Room {
        layout: Layout::Scroller,
        count: 4,
        mains: 1,
        area: WIDE,
        gaps: GAP,
    };
    let from = |window, direction| room.neighbour(&Splits::default(), window, direction);
    assert_eq!(from(1, Direction::Right), Some(2));
    assert_eq!(from(0, Direction::Left), None);
    assert_eq!(from(3, Direction::Right), None);
    assert_eq!(from(1, Direction::Down), None);
}

fn overlap(windows: &[Rect]) -> bool {
    windows.iter().enumerate().any(|(index, window)| {
        windows[index + 1..]
            .iter()
            .any(|other| window.intersects(*other))
    })
}

#[test]
fn only_layouts_that_differ_are_offered() {
    let two = [
        Layout::Dwindle,
        Layout::Rows,
        Layout::WideMain,
        Layout::Monocle,
    ];
    assert_eq!(Layout::distinct(2, WIDE), two);
    assert_eq!(Layout::distinct(1, WIDE), [Layout::Dwindle]);
    assert_eq!(Layout::distinct(5, WIDE), Layout::ALL);
    assert_eq!(Layout::Rows.next_for(2, WIDE), Layout::MainStack);
    assert_eq!(Layout::MainStack.next_for(2, WIDE), Layout::WideMain);
    assert_eq!(Layout::WideMain.next_for(2, WIDE), Layout::Centre);
    assert_eq!(Layout::Centre.next_for(2, WIDE), Layout::Monocle);
    assert_eq!(Layout::Rows.next_for(1, WIDE), Layout::Rows);
}

proptest! {
    #[test]
    fn windows_stay_inside_and_never_overlap(
        layout in prop::sample::select(Layout::ALL),
        count in 0_usize..40,
        (x, y, width, height) in (-5000..5000, -5000..5000, 0..4000, 0..4000),
        gap in -5..200,
    ) {
        let area = Rect::new(x, y, width, height);
        let windows = layout.arrange(count, area, Gaps::even(Gap(gap)));
        prop_assert_eq!(windows.len(), count);
        prop_assert!(windows.iter().all(|window| area.contains(*window)));
        prop_assert!(!layout.keeps_apart() || !overlap(&windows));
        let is_visible = |window: &Rect| window.width > 0 && window.height > 0;
        prop_assert!(width < ROOMY || height < ROOMY || windows.iter().all(is_visible));
    }

    #[test]
    fn extreme_values_never_panic(
        layout in prop::sample::select(Layout::ALL),
        count in 0_usize..50,
        [x, y, width, height, gap] in any::<[i32; 5]>(),
    ) {
        let windows = layout.arrange(count, Rect::new(x, y, width, height), Gaps::even(Gap(gap)));
        prop_assert_ne!(neighbour(&windows, 0, Direction::Left), Some(0));
        prop_assert_eq!(windows.len(), count);
    }
}
