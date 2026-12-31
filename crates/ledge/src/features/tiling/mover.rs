//! Brings windows to their place with a spring, their size with them. A program that is slow to draw
//! itself gets its final size at once, then only moves: it must not hold the others back. While the
//! user pulls a border, the windows next to it follow without a spring.

use std::{
    collections::{HashMap, hash_map::Entry},
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

use ledge_core::{
    geometry::Rect,
    spring::{Motion, Purpose, Spring},
    tokens::Dip,
};
use ledge_win::{
    surface::{Bounds, wait_for_frame},
    windows_list::{self, Slide, WindowId, WindowState},
};

use crate::{
    features::placement::{to_bounds, to_rect},
    worker::{Reporter, Wake, wait},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub window: WindowId,
    pub place: Rect,
    /// How the window ends.
    pub state: WindowState,
}

pub struct Arrangement {
    pub moves: Vec<Move>,
    pub motion: Motion,
    /// The window whose border the user holds. The others then stay glued to it, without a spring.
    pub held: Option<WindowId>,
}

impl Arrangement {
    /// Takes over the moves left undone, except those of the window in the hands of the user.
    fn absorb(&mut self, older: Self) {
        let left: Vec<Move> = older
            .moves
            .into_iter()
            .filter(|old| self.moves.iter().all(|new| new.window != old.window))
            .filter(|old| self.held != Some(old.window))
            .collect();
        self.moves.extend(left);
    }
}

pub enum Report {
    /// The windows that did not go to their place.
    Refused(Vec<WindowId>),
    /// The windows that stayed larger than asked.
    Limits(Vec<Limit>),
}

/// The smallest size a window accepts, as far as it showed. Zero where it obeyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    pub window: WindowId,
    pub size: (i32, i32),
}

/// A terminal rounds its size to whole letters: that is not a refusal.
pub const ROUNDING: i32 = 32;

/// A program that needs longer than this for a new size would make the movement jerk.
const SLOW: Duration = Duration::from_millis(12);

struct Travel {
    slide: Slide,
    from: Rect,
    to: Rect,
    /// The size changes on the way. False once the window has its final size.
    grows: bool,
}

impl Travel {
    /// A window that closes or refuses meanwhile is told by `finish`.
    fn advance(&mut self, position: Part) {
        let (from, to) = (self.from, self.to);
        let x = position.between(from.x, to.x);
        let y = position.between(from.y, to.y);
        if !self.grows {
            let _is_moved = self.slide.move_to(x, y);
            return;
        }
        let width = position.between(from.width, to.width);
        let height = position.between(from.height, to.height);
        let started = Instant::now();
        let place = to_bounds(Rect::new(x, y, width, height));
        let is_refused = self.slide.resize_to(place).is_err();
        if is_refused || started.elapsed() > SLOW {
            self.grows = false;
            let last = to_bounds(Rect::new(x, y, to.width, to.height));
            let _is_resized = self.slide.resize_to(last);
        }
    }
}

pub fn run(requests: &Receiver<Arrangement>, reporter: &Reporter<Report>) {
    let mut newer = None;
    let mut grips = HashMap::new();
    loop {
        let mut arrangement = match newer.take() {
            Some(arrangement) => arrangement,
            None => match wait(requests, None) {
                Wake::Request(arrangement) => arrangement,
                _ => return,
            },
        };
        // Only the newest place of a window counts.
        for mut newest in requests.try_iter() {
            newest.absorb(arrangement);
            arrangement = newest;
        }
        if arrangement.held.is_some() {
            let limits = follow(&arrangement.moves, &mut grips);
            if !limits.is_empty() && !reporter.report(Report::Limits(limits)) {
                return;
            }
            continue;
        }
        grips.clear();
        newer = settle(arrangement, requests, reporter);
    }
}

/// Puts windows at their place at once. `grips` keeps the borders of each window during the drag: Windows reports wrong
/// ones while a window changes.
fn follow(moves: &[Move], grips: &mut HashMap<WindowId, Slide>) -> Vec<Limit> {
    moves
        .iter()
        .filter_map(|wanted| {
            if windows_list::state(wanted.window) != WindowState::Normal {
                return None;
            }
            let grip = match grips.entry(wanted.window) {
                Entry::Occupied(known) => *known.get(),
                Entry::Vacant(free) => *free.insert(Slide::new(wanted.window).ok()?),
            };
            // `finish` tells about the windows that cannot move, once the drag ends.
            let taken = grip.resize_to(to_bounds(wanted.place)).ok()?;
            limit(wanted, to_rect(taken))
        })
        .collect()
}

/// Brings the windows to their place with a spring. Returns the request that interrupted it.
fn settle(
    arrangement: Arrangement,
    requests: &Receiver<Arrangement>,
    reporter: &Reporter<Report>,
) -> Option<Arrangement> {
    let mut travels: Vec<Travel> = arrangement.moves.iter().filter_map(prepare).collect();
    if let Some(mut newer) = slide(&mut travels, arrangement.motion, requests) {
        // It starts from where the windows are now.
        newer.absorb(arrangement);
        return Some(newer);
    }
    let mut reports = vec![finish(&arrangement.moves)];
    let limits: Vec<Limit> = arrangement.moves.iter().filter_map(settled_limit).collect();
    if !limits.is_empty() {
        reports.push(Report::Limits(limits));
    }
    // When nobody listens any more, the requests end too.
    let _is_heard = reports.into_iter().all(|report| reporter.report(report));
    None
}

/// Gets a window ready to leave. `None` when it cannot move: `finish` tells.
fn prepare(wanted: &Move) -> Option<Travel> {
    let from = to_rect(windows_list::visible_bounds(wanted.window).ok()?);
    let is_hidden = windows_list::state(wanted.window) == WindowState::Minimised;
    if is_hidden || from == wanted.place {
        return None;
    }
    let has_new_size = (from.width, from.height) != (wanted.place.width, wanted.place.height);
    let is_free = windows_list::state(wanted.window) == WindowState::Normal;
    if !is_free {
        let resized = Rect::new(from.x, from.y, wanted.place.width, wanted.place.height);
        windows_list::move_to(wanted.window, to_bounds(resized)).ok()?;
    }
    Some(Travel {
        slide: Slide::new(wanted.window).ok()?,
        from,
        to: wanted.place,
        grows: is_free && has_new_size,
    })
}

/// Returns the request that interrupted the movement.
fn slide(
    travels: &mut [Travel],
    motion: Motion,
    requests: &Receiver<Arrangement>,
) -> Option<Arrangement> {
    let now = Instant::now();
    let mut progress = Spring::new(0.0, motion, now).with_travel(longest(travels)?);
    progress.retarget_for(Purpose::Close, 1.0, now);
    while !progress.is_settled(Instant::now()) {
        if let Ok(newer) = requests.try_recv() {
            return Some(newer);
        }
        let position = Part::of(progress.sample(Instant::now()).position);
        for travel in &mut *travels {
            travel.advance(position);
        }
        wait_for_frame();
    }
    None
}

fn finish(moves: &[Move]) -> Report {
    // The user minimised or maximised a window on its way: that wins.
    let is_kept = |wanted: &&Move| {
        wanted.state != WindowState::Normal
            || windows_list::state(wanted.window) == WindowState::Normal
    };
    let refused = moves
        .iter()
        .filter(is_kept)
        .filter(|wanted| place(wanted).is_err());
    Report::Refused(refused.map(|wanted| wanted.window).collect())
}

/// The limit of a window that has arrived. Windows may still report its former size for a moment, so a window that
/// seems too large is read again.
fn settled_limit(wanted: &Move) -> Option<Limit> {
    if windows_list::state(wanted.window) != WindowState::Normal {
        return None;
    }
    let read = || {
        limit(
            wanted,
            to_rect(windows_list::visible_bounds(wanted.window).ok()?),
        )
    };
    read()?;
    wait_for_frame();
    wait_for_frame();
    read()
}

/// `None` when the window took the size asked, or nearly.
fn limit(wanted: &Move, taken: Rect) -> Option<Limit> {
    let refused = |asked: i32, got: i32| if got > asked + ROUNDING { got } else { 0 };
    let size = (
        refused(wanted.place.width, taken.width),
        refused(wanted.place.height, taken.height),
    );
    (size != (0, 0)).then_some(Limit {
        window: wanted.window,
        size,
    })
}

fn place(wanted: &Move) -> ledge_win::Result<()> {
    let target: Bounds = to_bounds(wanted.place);
    windows_list::move_to(wanted.window, target)?;
    match wanted.state {
        WindowState::Normal => Ok(()),
        WindowState::Maximised => windows_list::maximise(wanted.window),
        WindowState::Minimised => windows_list::minimise(wanted.window),
    }
}

/// `None` when nothing travels.
fn longest(travels: &[Travel]) -> Option<Dip> {
    let distance = |travel: &Travel| {
        let across = travel.from.x.abs_diff(travel.to.x);
        across.max(travel.from.y.abs_diff(travel.to.y))
    };
    let pixels = travels.iter().map(distance).max()?;
    Some(Dip(
        u16::try_from(pixels).map_or(f32::from(u16::MAX), f32::from)
    ))
}

/// How much of the way is done, in whole steps: positions on the screen are whole numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Part(i64);

impl Part {
    const WHOLE: u16 = 10_000;

    /// The largest step that is not past `progress`, a value from 0 to 1.
    fn of(progress: f64) -> Self {
        let wanted = progress.clamp(0.0, 1.0) * f64::from(Self::WHOLE);
        let steps = (0..14).rev().fold(0_u16, |value, bit| {
            let candidate = value | (1 << bit);
            if f64::from(candidate) <= wanted {
                candidate
            } else {
                value
            }
        });
        Self(i64::from(steps))
    }

    fn between(self, from: i32, to: i32) -> i32 {
        let whole = i64::from(Self::WHOLE);
        let distance = i64::from(to) - i64::from(from);
        i32::try_from(i64::from(from) + distance * self.0 / whole).unwrap_or(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_goes_from_one_end_to_the_other() {
        let positions = [-1.0, 0.0, 0.5, 1.0, 2.0].map(|part| Part::of(part).between(-100, 300));
        assert_eq!(positions, [-100, -100, 100, 300, 300]);
    }

    fn step(number: u32, held: Option<u32>) -> Arrangement {
        Arrangement {
            moves: vec![Move {
                window: WindowId::from_number(number),
                place: Rect::new(0, 0, 400, 300),
                state: WindowState::Normal,
            }],
            motion: Motion::default(),
            held: held.map(WindowId::from_number),
        }
    }

    #[test]
    fn unfinished_moves_go_on_except_for_the_window_in_the_hands_of_the_user() {
        let windows = |newer: Arrangement| {
            let mut merged = newer;
            merged.absorb(step(2, None));
            merged.moves.len()
        };
        assert_eq!(windows(step(1, None)), 2);
        assert_eq!(windows(step(2, None)), 1);
        assert_eq!(windows(step(1, Some(2))), 1);
    }

    #[test]
    fn a_window_that_stays_larger_shows_its_limit() {
        let step = step(1, None);
        let size = |width, height| {
            let taken = Rect::new(0, 0, width, height);
            limit(&step.moves[0], taken).map(|limit| limit.size)
        };
        assert_eq!(size(400, 300), None);
        assert_eq!(size(408, 290), None);
        assert_eq!(size(500, 300), Some((500, 0)));
        assert_eq!(size(500, 600), Some((500, 600)));
    }
}
