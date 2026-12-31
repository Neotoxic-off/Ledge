//! The spaces Ledge starts with, and how one is filled.

use super::{Placement, SavedWindow, Space, SpaceNotifications, SpaceNumber, Target, WindowState};
use crate::geometry::Rect;
use crate::identity::MonitorId;
use crate::tiling::{Gap, Layout};

/// Empty until the user picks their apps.
const READY_MADE: [(&str, u8); 8] = [
    ("Work", 1),
    ("Gaming", 2),
    ("Code", 3),
    ("Create", 4),
    ("Study", 5),
    ("Music", 6),
    ("Web", 7),
    ("Evening", 8),
];
/// Part of the work area that a window without a place takes, in quarters.
const LOOSE_QUARTERS: i32 = 3;

/// Where the windows picked by the user go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub monitor: MonitorId,
    pub work_area: Rect,
}

#[must_use]
pub fn ready_made() -> Vec<Space> {
    READY_MADE
        .into_iter()
        .map(|(name, number)| Space {
            name: name.to_owned(),
            number: SpaceNumber::try_from(number).ok(),
            windows: Vec::new(),
            notifications: SpaceNotifications::default(),
        })
        .collect()
}

/// The first digit that opens no space yet.
#[must_use]
pub fn first_free_number(spaces: &[Space]) -> Option<SpaceNumber> {
    (1..=9)
        .filter_map(|number| SpaceNumber::try_from(number).ok())
        .find(|number| spaces.iter().all(|space| space.number != Some(*number)))
}

/// Adds a window to a space. As long as the windows share the screen equally they go on doing so; once the user has
/// placed them otherwise, the new one goes to the middle and the others stay.
pub fn add_window(windows: &mut Vec<SavedWindow>, target: Target, title: String, screen: &Screen) {
    let shares_equally =
        windows
            .iter()
            .map(|window| &window.placement)
            .eq(shared(windows.len(), screen).iter());
    windows.push(SavedWindow {
        target,
        title,
        placement: place(middle(screen.work_area), screen),
    });
    if shares_equally {
        let placements = shared(windows.len(), screen);
        for (window, placement) in windows.iter_mut().zip(placements) {
            window.placement = placement;
        }
    }
}

fn shared(count: usize, screen: &Screen) -> Vec<Placement> {
    Layout::preferred(screen.work_area)
        .arrange(count, screen.work_area, Gap::default())
        .into_iter()
        .map(|window| place(window, screen))
        .collect()
}

fn middle(area: Rect) -> Rect {
    let (width, height) = (
        area.width / 4 * LOOSE_QUARTERS,
        area.height / 4 * LOOSE_QUARTERS,
    );
    Rect::new(
        area.x.saturating_add((area.width - width) / 2),
        area.y.saturating_add((area.height - height) / 2),
        width,
        height,
    )
}

fn place(window: Rect, screen: &Screen) -> Placement {
    Placement::new(
        screen.monitor.clone(),
        WindowState::Normal,
        window,
        screen.work_area,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::AppId;

    const AREA: Rect = Rect::new(0, 0, 1000, 800);

    fn screen() -> Screen {
        Screen {
            monitor: MonitorId("main".into()),
            work_area: AREA,
        }
    }

    fn add(windows: &mut Vec<SavedWindow>, name: &str) {
        let target = Target::App {
            id: AppId(name.into()),
            arguments: Vec::new(),
        };
        add_window(windows, target, name.into(), &screen());
    }

    fn rects(windows: &[SavedWindow]) -> Vec<Rect> {
        windows
            .iter()
            .map(|window| window.placement.rect(AREA))
            .collect()
    }

    #[test]
    fn added_windows_share_the_screen() {
        let mut windows = Vec::new();
        add(&mut windows, "a");
        add(&mut windows, "b");
        let halves = [Rect::new(8, 8, 488, 784), Rect::new(504, 8, 488, 784)];
        assert_eq!(rects(&windows), halves);
    }

    #[test]
    fn windows_placed_by_the_user_stay_where_they_are() {
        let mut windows = Vec::new();
        add(&mut windows, "a");
        let chosen = Rect::new(100, 100, 300, 300);
        windows[0].placement = place(chosen, &screen());
        add(&mut windows, "b");
        assert_eq!(rects(&windows), [chosen, Rect::new(125, 100, 750, 600)]);
    }

    #[test]
    fn eight_spaces_leave_the_last_digit_free() {
        let mut spaces = ready_made();
        assert_eq!(first_free_number(&spaces).map(u8::from), Some(9));
        spaces[2].number = None;
        assert_eq!(first_free_number(&spaces).map(u8::from), Some(3));
    }
}
