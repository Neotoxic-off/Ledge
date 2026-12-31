//! The lyrics in the music panel.

use std::{rc::Rc, time::Duration, time::Instant};

use ledge_net::lyrics::{Lyrics, SyncedLyrics};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{LyricsState, Playing, view::MusicAction};
use crate::ui::{Document, Rows, Scroll, TextRole, Ui};

const LINE: f32 = 28.0;
/// Lines shown before the one that is sung.
const LINES_BEFORE: usize = 3;
const GAP: f32 = 12.0;

#[derive(Default)]
pub struct LyricsPane {
    pub scroll: Scroll,
    /// The lyrics without timing, laid out once per song.
    plain: Option<(Rc<Lyrics>, Document)>,
}

impl LyricsPane {
    pub fn draw(
        &mut self,
        ui: &mut Ui<'_, '_, MusicAction>,
        area: Rect,
        (state, playing): (LyricsState, &Playing),
    ) -> Result<()> {
        let lyrics = match state {
            LyricsState::Searching => return ui.paragraph("Looking for the lyrics.", area),
            LyricsState::Missing => {
                return ui.paragraph("No lyrics are known for this song.", area);
            }
            LyricsState::Failed => {
                let help =
                    "The lyrics service did not answer. Turn the lyrics off and on to try again.";
                return ui.paragraph(help, area);
            }
            LyricsState::Found(lyrics) => lyrics,
        };
        match &*lyrics {
            Lyrics::Instrumental => ui.paragraph("This song has no words.", area),
            Lyrics::Synced(lines) => {
                draw_synced(ui, area, lines, playing.position_at(Instant::now()))
            }
            Lyrics::Plain(text) => {
                let is_other = |(known, _): &(Rc<Lyrics>, _)| !Rc::ptr_eq(known, &lyrics);
                if self.plain.as_ref().is_none_or(is_other) {
                    self.plain = Some((Rc::clone(&lyrics), Document::new(text.as_str())));
                    self.scroll = Scroll::default();
                }
                self.draw_plain(ui, area)
            }
        }
    }

    fn draw_plain(&mut self, ui: &mut Ui<'_, '_, MusicAction>, area: Rect) -> Result<()> {
        let Some((_, document)) = &mut self.plain else {
            return Ok(());
        };
        let height = document.fit(ui.canvas, area.width - GAP)?;
        ui.scrolled(area, height, &mut self.scroll, |ui, content| {
            document.draw(ui, content, area)
        })
    }
}

/// The line that is sung with those around it.
fn draw_synced(
    ui: &Ui<'_, '_, MusicAction>,
    area: Rect,
    lyrics: &SyncedLyrics,
    position: Duration,
) -> Result<()> {
    let lines = lyrics.lines();
    let started = lines.partition_point(|line| line.start <= position);
    let first = started.saturating_sub(1 + LINES_BEFORE);
    let mut rows = Rows::new(area, 0.0);
    for (index, line) in lines.iter().enumerate().skip(first) {
        let row = rows.row(LINE);
        if row.bottom() > area.bottom() {
            break;
        }
        if index + 1 == started {
            ui.text(line.text.as_str(), row, TextRole::Strong)?;
        } else {
            ui.note(line.text.as_str(), row, Align::Left)?;
        }
    }
    Ok(())
}
