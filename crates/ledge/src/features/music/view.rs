//! The music panel: the song, its controls and its lyrics.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use ledge_core::{settings::Feature, switch::Switch};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    media::MediaCommand,
};

use super::{Music, Playing, lyrics_pane::LyricsPane, toggle};
use crate::{
    panel::{PanelSize, Response, View},
    preferences::Preferences,
    ui::{Gesture, Point, Rows, Slot, TextRole, Ui, draw_icon},
};

const WIDTH: f32 = 420.0;
const PADDING: f32 = 20.0;
const GAP: f32 = 12.0;
const COVER: f32 = 112.0;
const COVER_RADIUS: f32 = 10.0;
const LINE: f32 = 26.0;
const SLIDER: f32 = 52.0;
const BUTTONS: f32 = 44.0;
const SIDE_BUTTON: f32 = 88.0;
const TOGGLE: f32 = 40.0;
const LYRICS: f32 = 252.0;
const EMPTY: f32 = 40.0;
const MUSIC_ICON: char = '\u{E8D6}';
/// One notch of the wheel, in seconds.
const STEP: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicAction {
    Seek,
    Send(MediaCommand),
    ToggleLyrics,
}

pub struct MusicView {
    music: Rc<Music>,
    preferences: Rc<Preferences>,
    seen: u64,
    lyrics: LyricsPane,
}

impl MusicView {
    pub fn new(music: Rc<Music>, preferences: Rc<Preferences>) -> Self {
        music.set_watched(true);
        let view = Self {
            seen: music.revision(),
            music,
            preferences,
            lyrics: LyricsPane::default(),
        };
        view.update_lyrics();
        view
    }

    fn lyrics_switch(&self) -> Switch {
        self.preferences.get().feature(Feature::Lyrics)
    }

    fn update_lyrics(&self) {
        if self.lyrics_switch().is_on() {
            self.music.look_for_lyrics();
        }
    }

    fn toggle_lyrics(&self) {
        let switch = self.lyrics_switch().toggled();
        self.preferences
            .change(|settings| settings.set_feature(Feature::Lyrics, switch));
        // Turning them on again also tries again after a failure.
        self.music.forget_lyrics();
        self.update_lyrics();
    }

    fn step(&self, steps: f32) {
        if let Some(playing) = self.music.playing()
            && let Some(part) = playing.part_at(Instant::now())
        {
            self.music
                .seek(narrow(part) + steps * STEP / playing.duration.as_secs_f32());
        }
    }

    fn draw_song(
        &self,
        ui: &mut Ui<'_, '_, MusicAction>,
        rows: &mut Rows,
        playing: &Playing,
    ) -> Result<()> {
        let row = rows.row(COVER);
        let cover = Rect::new(row.x, row.y, COVER, COVER);
        if let Some(picture) = self.music.cover() {
            let image = ui.canvas.load(&picture.large)?;
            ui.canvas.rounded_image(&image, cover, COVER_RADIUS)?;
        } else {
            ui.canvas.fill(cover, COVER_RADIUS, ui.theme.raised);
            draw_icon(ui.canvas, MUSIC_ICON, cover, ui.theme.muted)?;
        }
        let left = cover.right() + GAP;
        let texts = Rect::new(left, row.y + GAP, row.right() - left, COVER - GAP);
        let mut lines = Rows::new(texts, 0.0);
        ui.text(&playing.title, lines.row(LINE), TextRole::Title)?;
        ui.text(&playing.artist, lines.row(LINE), TextRole::Label)?;
        ui.note(&playing.album, lines.row(LINE), Align::Left)?;
        draw_position(ui, rows.row(SLIDER), playing)?;
        draw_buttons(ui, rows.row(BUTTONS), playing)
    }
}

impl View for MusicView {
    type Action = MusicAction;

    fn name(&self) -> &'static str {
        "Ledge music"
    }

    fn size(&self) -> PanelSize {
        let content = if self.music.playing().is_none() {
            EMPTY
        } else if self.lyrics_switch().is_on() {
            COVER + SLIDER + BUTTONS + TOGGLE + LYRICS + 4.0 * GAP
        } else {
            COVER + SLIDER + BUTTONS + TOGGLE + 3.0 * GAP
        };
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + content,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, MusicAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), GAP);
        let Some(playing) = self.music.playing() else {
            return ui.paragraph("Nothing plays. Start a song in any player.", rows.rest());
        };
        self.draw_song(ui, &mut rows, &playing)?;
        let is_on = self.lyrics_switch().is_on();
        let slot = Slot {
            area: rows.row(TOGGLE),
            name: "Lyrics (sends the title to lrclib.net)",
            action: MusicAction::ToggleLyrics,
        };
        ui.toggle(slot, is_on)?;
        if is_on {
            let state = self.music.lyrics();
            self.lyrics.draw(ui, rows.rest(), (state, &playing))?;
        }
        Ok(())
    }

    fn act(&mut self, action: MusicAction, gesture: Gesture) -> Response {
        match (action, gesture) {
            (MusicAction::Seek, Gesture::Slide(part)) => self.music.seek(part),
            (MusicAction::Seek, Gesture::Step(steps)) => self.step(steps),
            (MusicAction::Send(command), Gesture::Click) => self.music.send(command),
            (MusicAction::ToggleLyrics, Gesture::Click) => self.toggle_lyrics(),
            _ => return Response::Ignored,
        }
        Response::Redraw
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.lyrics.scroll.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        self.update_lyrics();
        let latest = self.music.revision();
        std::mem::replace(&mut self.seen, latest) != latest
    }
}

impl Drop for MusicView {
    fn drop(&mut self) {
        self.music.set_watched(false);
    }
}

fn draw_position(ui: &mut Ui<'_, '_, MusicAction>, area: Rect, playing: &Playing) -> Result<()> {
    let now = Instant::now();
    let position = clock(playing.position_at(now));
    let Some(part) = playing.part_at(now) else {
        return ui.note(&position, area, Align::Left);
    };
    let slot = Slot {
        area,
        name: "Position",
        action: MusicAction::Seek,
    };
    let shown = format!("{position} / {}", clock(playing.duration));
    ui.slider(slot, narrow(part), &shown)
}

fn draw_buttons(ui: &mut Ui<'_, '_, MusicAction>, area: Rect, playing: &Playing) -> Result<()> {
    let side = |left| Rect::new(left, area.y, SIDE_BUTTON, area.height);
    let (previous, next) = (side(area.x), side(area.right() - SIDE_BUTTON));
    let slot = |place, name, command| Slot {
        area: place,
        name,
        action: MusicAction::Send(command),
    };
    ui.icon_button(
        slot(previous, "Previous", MediaCommand::Previous),
        '\u{E892}',
    )?;
    let left = previous.right() + GAP;
    let middle = Rect::new(left, area.y, next.x - GAP - left, area.height);
    let (name, glyph) = toggle(playing.playback);
    ui.canvas
        .fill(middle, ui.theme.control_radius, ui.theme.accent);
    draw_icon(ui.canvas, glyph, middle, ui.theme.on_accent)?;
    ui.region(slot(middle, name, MediaCommand::TogglePlayback));
    ui.icon_button(slot(next, "Next", MediaCommand::Next), '\u{E893}')
}

/// Minutes and seconds, with hours when needed.
fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// A part from 0 to 1 needs no more precision to be drawn.
fn narrow(part: f64) -> f32 {
    Duration::try_from_secs_f64(part).map_or(0.0, |value| value.as_secs_f32())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_shows_hours_only_when_needed() {
        assert_eq!(clock(Duration::from_secs(62)), "1:02");
        assert_eq!(clock(Duration::from_secs(3725)), "1:02:05");
    }

    #[test]
    fn narrow_keeps_the_value() {
        assert!((narrow(0.25) - 0.25).abs() < f32::EPSILON);
        assert_eq!(narrow(-1.0), 0.0);
    }
}
