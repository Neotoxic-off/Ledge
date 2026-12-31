//! Slides windows to their place without making their programs work at each frame: every window
//! gets its new size once, then only moves.

use std::{sync::mpsc::Receiver, time::Instant};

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
}

impl Arrangement {
    fn absorb(&mut self, older: Self) {
        let left: Vec<Move> = older
            .moves
            .into_iter()
            .filter(|old| self.moves.iter().all(|new| new.window != old.window))
            .collect();
        self.moves.extend(left);
    }
}

/// The windows that did not go to their place.
pub struct Refused(pub Vec<WindowId>);

struct Travel {
    slide: Slide,
    from: Rect,
    to: Rect,
}

pub fn run(requests: &Receiver<Arrangement>, reporter: &Reporter<Refused>) {
    let mut newer = None;
    loop {
        let arrangement = match newer.take() {
            Some(arrangement) => arrangement,
            None => match wait(requests, None) {
                Wake::Request(arrangement) => arrangement,
                _ => return,
            },
        };
        let travels: Vec<Travel> = arrangement.moves.iter().filter_map(prepare).collect();
        newer = slide(&travels, arrangement.motion, requests);
        if let Some(newer) = &mut newer {
            // It starts from where the windows are now, and takes over the moves left undone.
            newer.absorb(arrangement);
        } else if !reporter.report(finish(&arrangement.moves)) {
            return;
        }
    }
}

/// Gives the window its final size where it stands. `None` when it cannot move: `finish` tells.
fn prepare(wanted: &Move) -> Option<Travel> {
    let from = to_rect(windows_list::visible_bounds(wanted.window).ok()?);
    let is_hidden = windows_list::state(wanted.window) == WindowState::Minimised;
    if is_hidden || from == wanted.place {
        return None;
    }
    let resized = Rect::new(from.x, from.y, wanted.place.width, wanted.place.height);
    windows_list::move_to(wanted.window, to_bounds(resized)).ok()?;
    Some(Travel {
        slide: Slide::new(wanted.window).ok()?,
        from,
        to: wanted.place,
    })
}

/// Returns the request that interrupted the movement.
fn slide(
    travels: &[Travel],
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
        for travel in travels {
            let x = position.between(travel.from.x, travel.to.x);
            let y = position.between(travel.from.y, travel.to.y);
            // A window that closes meanwhile has nothing left to show.
            let _is_moved = travel.slide.move_to(x, y);
        }
        wait_for_frame();
    }
    None
}

fn finish(moves: &[Move]) -> Refused {
    let refused = moves.iter().filter(|wanted| place(wanted).is_err());
    Refused(refused.map(|wanted| wanted.window).collect())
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
}
