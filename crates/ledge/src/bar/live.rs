//! The pills that exist only while something runs: a song, a download, a call.

use std::rc::Rc;

use ledge_win::{
    Result,
    apps::Icon,
    canvas::{Align, Rect},
};

use super::{content::PillAction, layout::BAR_HEIGHT};
use crate::{
    features::PanelKind,
    ui::{Slot, TextRole, Ui, draw_icon},
};

const INSET: f32 = 4.0;
const PICTURE: Rect = Rect::new(8.0, 9.0, 34.0, 34.0);
const PICTURE_RADIUS: f32 = 10.0;
const TEXT_LEFT: f32 = 52.0;
const TEXT_RIGHT: f32 = 16.0;
/// The title leaves room for the progress below it.
const TITLE_HEIGHT: f32 = 42.0;
const PROGRESS_TOP: f32 = 38.0;
const PROGRESS_HEIGHT: f32 = 3.0;

#[derive(Clone, PartialEq)]
pub struct LivePill {
    pub panel: PanelKind,
    /// What the pill is about, for screen readers.
    pub subject: &'static str,
    pub picture: Picture,
    pub title: String,
    pub progress: Option<Percent>,
    pub width: f32,
}

#[derive(Clone, PartialEq)]
pub enum Picture {
    Glyph(char),
    Cover(Rc<Icon>),
}

/// Whole percents, so that a pill is redrawn at most a hundred times from start to end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Percent(u8);

impl Percent {
    /// `value` goes from 0 to 1.
    pub fn of(value: f64) -> Self {
        let reached = (1..=100_u8)
            .rev()
            .find(|&step| f64::from(step) <= value * 100.0);
        Self(reached.unwrap_or(0))
    }

    pub fn of_total(done: u64, total: u64) -> Self {
        let percent = (u128::from(done) * 100).checked_div(u128::from(total));
        let percent = percent.and_then(|value| u8::try_from(value).ok());
        Self(percent.unwrap_or(0).min(100))
    }

    pub const fn get(self) -> u8 {
        self.0
    }

    pub fn part(self) -> f32 {
        f32::from(self.0) / 100.0
    }
}

impl LivePill {
    /// What screen readers announce.
    pub fn name(&self) -> String {
        format!("{}: {}", self.subject, self.title)
    }

    pub fn draw(
        &self,
        ui: &mut Ui<'_, '_, PillAction>,
        name: &str,
        action: PillAction,
    ) -> Result<()> {
        ui.region(Slot {
            area: Rect::new(0.0, 0.0, self.width, BAR_HEIGHT).inset(INSET),
            name,
            action,
        });
        let (canvas, theme) = (ui.canvas, ui.theme);
        match &self.picture {
            Picture::Glyph(glyph) => draw_icon(canvas, *glyph, PICTURE, theme.text)?,
            Picture::Cover(cover) => {
                canvas.rounded_image(&canvas.load(cover)?, PICTURE, PICTURE_RADIUS)?;
            }
        }
        let width = self.width - TEXT_LEFT - TEXT_RIGHT;
        let height = self.progress.map_or(BAR_HEIGHT, |_| TITLE_HEIGHT);
        let title = Rect::new(TEXT_LEFT, 0.0, width, height);
        let style = TextRole::Strong.style(theme.text, Align::Left);
        // Not with `text`: `name` is all that a screen reader gets, and the title may be a code.
        let line = canvas.text_map(&self.title, title, &style)?;
        canvas.draw_map(&line, style.color);
        if let Some(progress) = self.progress {
            let track = Rect::new(TEXT_LEFT, PROGRESS_TOP, width, PROGRESS_HEIGHT);
            ui.progress(track, progress.part());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_percent_is_reached_only_when_complete() {
        assert_eq!(Percent::of(0.0), Percent(0));
        assert_eq!(Percent::of(0.499), Percent(49));
        assert_eq!(Percent::of(1.0), Percent(100));
        assert_eq!(Percent::of(7.0), Percent(100));
        assert_eq!(Percent::of(f64::NAN), Percent(0));
        assert_eq!(Percent::of_total(1, 3), Percent(33));
        assert_eq!(Percent::of_total(u64::MAX, u64::MAX), Percent(100));
        assert_eq!(Percent::of_total(1, 0), Percent(0));
    }
}
