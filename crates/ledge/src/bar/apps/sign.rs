//! The progress and the badge that an app shows on its icon. Nothing here moves by itself.

use ledge_win::{
    Result,
    canvas::{Align, Canvas, Color, Rect},
    tray::{AppProgress, ProgressState},
};

use super::{ICON, SLOT};
use crate::{
    desktop::BarApp,
    ui::{TextRole, Theme},
};

const LINE_TOP: f32 = 37.0;
const LINE_HEIGHT: f32 = 2.0;
/// A paused line is cut into dashes of this length.
const DASH: f32 = 3.0;
const DASH_GAP: f32 = 2.0;
/// Work without a known end is three dots.
const DOT: f32 = 3.0;
const DOT_GAP: f32 = 4.0;
const BADGE: Rect = Rect::new(28.0, 24.0, 14.0, 14.0);
/// The badge stands out from the icon by a ring in the colour of the bar.
const RING: f32 = 1.0;
const RING_RADIUS: f32 = 4.0;
const FAILURE: Rect = Rect::new(4.0, 5.0, 14.0, 14.0);

/// What a screen reader adds to the name of the app.
pub fn describe(app: &BarApp) -> String {
    let progress = app
        .progress
        .map(|AppProgress { state, percent }| match state {
            ProgressState::Busy => ", busy".to_owned(),
            ProgressState::Normal => format!(", {percent}% done"),
            ProgressState::Paused => format!(", paused at {percent}%"),
            ProgressState::Failed => format!(", stopped by an error at {percent}%"),
        });
    let badge = app.badge.as_ref().map(|badge| {
        if badge.meaning.is_empty() {
            ", has a badge".to_owned()
        } else {
            format!(", {}", badge.meaning)
        }
    });
    progress.unwrap_or_default() + &badge.unwrap_or_default()
}

pub fn draw(canvas: &Canvas, theme: Theme, app: &BarApp, slot: Rect) -> Result<()> {
    if let Some(progress) = app.progress {
        draw_progress(canvas, theme, progress, slot)?;
    }
    if let Some(badge) = &app.badge {
        let place = Rect::new(slot.x + BADGE.x, BADGE.y, BADGE.width, BADGE.height);
        let ring = place.inset(-RING);
        canvas.fill(ring, RING_RADIUS, theme.background.with_alpha(1.0));
        canvas.image(&badge.image, place, 1.0);
    }
    Ok(())
}

/// Each state has its own shape, not only its own colour.
fn draw_progress(canvas: &Canvas, theme: Theme, progress: AppProgress, slot: Rect) -> Result<()> {
    let left = slot.x + (SLOT - ICON) / 2.0;
    let line = Rect::new(left, LINE_TOP, ICON, LINE_HEIGHT);
    let done = ICON * f32::from(progress.percent) / 100.0;
    let fill = |(start, width): (f32, f32), color: Color| {
        let part = Rect::new(left + start, LINE_TOP, width, LINE_HEIGHT);
        canvas.fill(part, LINE_HEIGHT / 2.0, color);
    };
    if matches!(
        progress.state,
        ProgressState::Normal | ProgressState::Failed
    ) {
        canvas.fill(line, LINE_HEIGHT / 2.0, theme.track);
    }
    match progress.state {
        ProgressState::Busy => {
            let start = (ICON - 3.0 * DOT - 2.0 * DOT_GAP) / 2.0;
            for dot in pieces(ICON - start, (DOT, DOT_GAP), start) {
                fill(dot, theme.accent);
            }
        }
        ProgressState::Normal => fill((0.0, done), theme.accent),
        ProgressState::Paused => {
            // Also cut where nothing is done yet: the shape tells the state at 0% too.
            for dash in pieces(ICON, (DASH, DASH_GAP), 0.0) {
                fill(dash, theme.track);
            }
            for dash in pieces(done, (DASH, DASH_GAP), 0.0) {
                fill(dash, theme.warn);
            }
        }
        ProgressState::Failed => {
            fill((0.0, done), theme.danger);
            draw_failure(canvas, theme, slot)?;
        }
    }
    Ok(())
}

fn draw_failure(canvas: &Canvas, theme: Theme, slot: Rect) -> Result<()> {
    let sign = Rect::new(slot.x + FAILURE.x, FAILURE.y, FAILURE.width, FAILURE.height);
    canvas.fill(sign, FAILURE.height / 2.0, theme.danger);
    let ink = theme.background.with_alpha(1.0);
    canvas.text("!", sign, &TextRole::Caption.style(ink, Align::Center))
}

/// The start and the width of each piece from `start` to `end`. The last one can be shorter.
fn pieces(end: f32, (width, gap): (f32, f32), start: f32) -> impl Iterator<Item = (f32, f32)> {
    std::iter::successors(Some(start), move |piece| Some(piece + width + gap))
        .take_while(move |piece| *piece < end)
        .map(move |piece| (piece, width.min(end - piece)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::{AppKey, AppState};

    fn app(progress: Option<(ProgressState, u8)>) -> BarApp {
        BarApp {
            key: AppKey::Program("a".into()),
            id: None,
            name: "Files".to_owned(),
            icon: None,
            windows: Vec::new(),
            processes: Vec::new(),
            programs: Vec::new(),
            state: AppState::Background,
            progress: progress.map(|(state, percent)| AppProgress { state, percent }),
            badge: None,
        }
    }

    #[test]
    fn every_state_is_said_in_words() {
        let said = |state| describe(&app(Some((state, 40))));
        assert_eq!(said(ProgressState::Normal), ", 40% done");
        assert_eq!(said(ProgressState::Paused), ", paused at 40%");
        assert_eq!(said(ProgressState::Failed), ", stopped by an error at 40%");
        assert_eq!(said(ProgressState::Busy), ", busy");
        assert_eq!(describe(&app(None)), "");
    }

    #[test]
    fn a_line_is_cut_into_pieces() {
        let dashes: Vec<(f32, f32)> = pieces(7.0, (3.0, 2.0), 0.0).collect();
        assert_eq!(dashes, [(0.0, 3.0), (5.0, 2.0)]);
        assert_eq!(pieces(0.0, (3.0, 2.0), 0.0).count(), 0);
        assert_eq!(pieces(19.5, (3.0, 4.0), 2.5).count(), 3);
    }
}
