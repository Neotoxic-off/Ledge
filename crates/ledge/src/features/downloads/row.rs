//! One download of the panel: what it is, how far it is, and its buttons.

use std::time::Duration;

use ledge_core::downloads::{Download, State, format_eta};
use ledge_net::Order;
use ledge_win::{Result, canvas::Rect};

use super::{
    orders::{Errand, Row, Stage},
    view::{DownloadAction, GAP},
};
use crate::ui::{Slot, Ui, draw_icon};

pub const ROW: f32 = 60.0;
const ICON: f32 = 40.0;
/// How much is done, around the icon.
const RING: f32 = 3.0;
const BUTTON: f32 = 32.0;
const KEEP_WIDTH: f32 = 64.0;
const CANCEL_WIDTH: f32 = 128.0;
const PAUSE_ICON: char = '\u{E769}';
const RESUME_ICON: char = '\u{E768}';
const CANCEL_ICON: char = '\u{E711}';

/// `index` is the place of the row in the list. `is_asked` when its cancellation must be confirmed.
pub fn draw_row(
    ui: &mut Ui<'_, '_, DownloadAction>,
    area: Rect,
    (index, row): (usize, &Row),
    is_asked: bool,
) -> Result<()> {
    let download = &row.download;
    let icon = Rect::new(area.x, area.y, ICON, area.height);
    draw_icon(ui.canvas, glyph(download.state), icon, ui.theme.muted)?;
    if let (State::Active | State::Queued | State::Paused, Some(progress)) =
        (download.state, download.progress())
    {
        ui.canvas.arc(icon, 1.0, RING, ui.theme.track)?;
        let part = narrow(progress.get());
        ui.canvas.arc(icon, part, RING, ui.theme.accent)?;
    }
    let left = icon.right() + GAP;
    let right = if row.offers.is_empty() {
        area.right()
    } else if is_asked {
        draw_question(ui, area, index)?
    } else {
        draw_orders(ui, area, (index, row))?
    };
    let texts = Rect::new(left, area.y, right - left - GAP, area.height);
    let detail = row.errand.map_or_else(|| detail(download), outcome);
    ui.two_lines(&download.name, &detail, texts)
}

/// One button per order, the last one at the right. Returns where they begin.
fn draw_orders(
    ui: &mut Ui<'_, '_, DownloadAction>,
    area: Rect,
    (index, row): (usize, &Row),
) -> Result<f32> {
    let width: f32 = row.offers.iter().map(|_| BUTTON).sum();
    let first = area.right() - GAP - width;
    let mut left = first;
    for &order in row.offers {
        let (verb, glyph) = match order {
            Order::Pause => ("Pause", PAUSE_ICON),
            Order::Resume => ("Resume", RESUME_ICON),
            Order::Cancel => ("Cancel", CANCEL_ICON),
        };
        let action = if order == Order::Cancel {
            DownloadAction::AskCancel(index)
        } else {
            DownloadAction::Order(index, order)
        };
        let slot = Slot {
            area: button_place(area, left, BUTTON),
            name: &format!("{verb} {}", row.download.name),
            action,
        };
        ui.icon_button(slot, glyph)?;
        left += BUTTON;
    }
    Ok(first)
}

/// Two buttons in place of the two orders. The one that changes nothing takes the place and the
/// focus of the first click, so that a double click never cancels.
fn draw_question(ui: &mut Ui<'_, '_, DownloadAction>, area: Rect, index: usize) -> Result<f32> {
    let keep = area.right() - GAP - KEEP_WIDTH;
    let cancel = keep - GAP - CANCEL_WIDTH;
    ui.danger_button(Slot {
        area: button_place(area, cancel, CANCEL_WIDTH),
        name: "Cancel download",
        action: DownloadAction::Order(index, Order::Cancel),
    })?;
    ui.button(Slot {
        area: button_place(area, keep, KEEP_WIDTH),
        name: "Keep",
        action: DownloadAction::Keep,
    })?;
    Ok(cancel)
}

fn button_place(row: Rect, left: f32, width: f32) -> Rect {
    Rect::new(left, row.y + (row.height - BUTTON) / 2.0, width, BUTTON)
}

const fn glyph(state: State) -> char {
    match state {
        State::Active => super::DOWNLOAD_ICON,
        State::Queued => '\u{E916}',
        State::Paused => PAUSE_ICON,
        State::Done => '\u{E73E}',
        State::Failed => '\u{E783}',
    }
}

fn outcome(errand: Errand) -> String {
    let (doing, verb) = match errand.order {
        Order::Pause => ("Pausing", "pause"),
        Order::Resume => ("Resuming", "resume"),
        Order::Cancel => ("Cancelling", "cancel"),
    };
    match errand.stage {
        Stage::Sent | Stage::Accepted => format!("{doing}..."),
        Stage::Refused => format!("Could not {verb}: refused"),
        Stage::NoAnswer => format!("Could not {verb}: no answer"),
    }
}

fn detail(download: &Download) -> String {
    let received = match download.total {
        Some(total) => format!("{} of {total}", download.received()),
        None => download.received().to_string(),
    };
    match download.state {
        State::Active => {
            let eta = download.eta().map(format_eta);
            let left = eta.map_or(String::new(), |eta| format!(", {eta} left"));
            format!("{received}, {}{left}", download.speed())
        }
        State::Queued => format!("Waiting, {received}"),
        State::Paused => format!("Paused, {received}"),
        State::Done => format!("Complete, {}", download.received()),
        State::Failed => format!("Failed, {received}"),
    }
}

/// A part from 0 to 1 needs no more precision to be drawn.
fn narrow(part: f64) -> f32 {
    Duration::try_from_secs_f64(part).map_or(0.0, |value| value.as_secs_f32())
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use ledge_core::downloads::{ByteCount, DownloadId};
    use ledge_net::TransferState;

    use super::{super::orders::offers_in, *};

    fn download() -> Download {
        let total = Some(ByteCount(2048));
        let id = DownloadId("a".to_owned());
        let name = "file".to_owned();
        Download::new(id, name, total, ByteCount(1024), Instant::now())
    }

    #[test]
    fn detail_says_the_state_in_words() {
        let mut download = download();
        let states = [
            (State::Paused, "Paused, 1.0 KB of 2.0 KB"),
            (State::Queued, "Waiting, 1.0 KB of 2.0 KB"),
            (State::Failed, "Failed, 1.0 KB of 2.0 KB"),
        ];
        for (state, expected) in states {
            download.state = state;
            assert_eq!(detail(&download), expected);
        }
    }

    #[test]
    fn outcome_says_what_happens_to_the_order() {
        let now = Instant::now();
        let mut row = Row {
            download: download(),
            offers: offers_in(TransferState::Downloading),
            errand: None,
        };
        row.start(Order::Cancel, now);
        assert_eq!(row.errand.map(outcome).as_deref(), Some("Cancelling..."));
        row.answer(Order::Cancel, Stage::Refused, now);
        let refused = row.errand.map(outcome);
        assert_eq!(refused.as_deref(), Some("Could not cancel: refused"));
    }
}
