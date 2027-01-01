//! What plays now, in one row with its buttons.

use ledge_win::{
    Result,
    canvas::{Align, Rect},
    media::MediaCommand,
};

use super::view::DayAction;
use crate::{
    features::{
        PanelKind,
        music::{Playing, toggle},
    },
    ui::{Slot, TextRole, Ui},
};

pub const PLAYER: f32 = 52.0;
const BUTTON: f32 = 36.0;
const INSET: f32 = 12.0;
const LINE: f32 = 18.0;

/// The words open the panel of the music.
pub fn draw_player(ui: &mut Ui<'_, '_, DayAction>, row: Rect, playing: &Playing) -> Result<()> {
    ui.canvas
        .fill(row, ui.theme.control_radius, ui.theme.raised);
    let top = row.y + (row.height - BUTTON) / 2.0;
    let toggled = toggle(playing.playback);
    let buttons = [
        ("Next", '\u{E893}', MediaCommand::Next),
        (toggled.0, toggled.1, MediaCommand::TogglePlayback),
        ("Previous", '\u{E892}', MediaCommand::Previous),
    ];
    let mut left = row.right() - INSET / 2.0;
    for (name, glyph, command) in buttons {
        left -= BUTTON;
        let slot = Slot {
            area: Rect::new(left, top, BUTTON, BUTTON),
            name,
            action: DayAction::Media(command),
        };
        ui.icon_button(slot, glyph)?;
    }
    let words = Rect::new(row.x, row.y, left - row.x, row.height);
    ui.quiet_region(Slot {
        area: words,
        name: &format!("Music: {}", playing.title),
        action: DayAction::Open(PanelKind::Music),
    });
    let width = words.width - 2.0 * INSET;
    let title = Rect::new(
        row.x + INSET,
        row.y + (row.height - 2.0 * LINE) / 2.0,
        width,
        LINE,
    );
    ui.text(&playing.title, title, TextRole::Strong)?;
    let artist = Rect::new(title.x, title.bottom(), width, LINE);
    ui.note(&playing.artist, artist, Align::Left)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use ledge_win::media::Playback;

    use super::*;
    use crate::pictures::{Outcome, quiet_ui, save, theme};

    #[test]
    #[ignore = "writes pictures to look at"]
    fn picture_of_the_player() -> Outcome {
        let playing = Playing {
            title: "A song with a name far too long for this row".to_owned(),
            artist: "The Harbour Band".to_owned(),
            album: String::new(),
            playback: Playback::Playing,
            position: Duration::ZERO,
            duration: Duration::from_secs(180),
            read_at: Instant::now(),
        };
        save("player", (360.0, 84.0), |canvas| {
            theme().draw_ground(canvas, Rect::new(0.0, 0.0, 360.0, 84.0), 0.0)?;
            let row = Rect::new(16.0, 16.0, 328.0, PLAYER);
            draw_player(&mut quiet_ui(canvas, theme()), row, &playing)
        })
    }
}
