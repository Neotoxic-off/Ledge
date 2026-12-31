//! The language the keyboard types in, shown only when there is a choice.

use std::{cell::Cell, rc::Rc};

use ledge_win::{
    Result,
    canvas::{Align, Rect},
    language::{self, InputLanguage},
    windows_list::{self, WindowId},
};

use super::quick::{Command, Quick};
use crate::{
    panel::{PanelSize, Response, View},
    ui::{Gesture, Rows, Slot, TextRole, Ui},
};

const WIDTH: f32 = 260.0;
const PADDING: f32 = 8.0;
const ROW: f32 = 36.0;
const GLYPH: f32 = 36.0;
const CODE: f32 = 48.0;
const SEPARATION: f32 = 9.0;
const CHECK: char = '\u{E73E}';
const GEAR: char = '\u{E713}';
const SETTINGS: &str = "Language settings";
const SETTINGS_PAGE: &str = "ms-settings:regionlanguage";

/// Whether there is a choice, counted again now and then: the bar asks at every drawing.
#[derive(Default)]
pub struct InputLanguages {
    has_choice: Cell<bool>,
    /// What the wheel turned since the last change.
    turned: Cell<f32>,
}

impl InputLanguages {
    pub fn count(&self) {
        self.has_choice.set(language::installed().len() > 1);
    }

    /// Goes to the next language when the wheel goes down, and to the previous one when it goes up.
    pub fn turn(&self, steps: f32) -> Result<()> {
        let total = self.turned.get() + steps;
        if total.abs() < 1.0 {
            self.turned.set(total);
            return Ok(());
        }
        self.turned.set(0.0);
        let installed = language::installed();
        let (Some(current), Some(window)) = (language::current(), windows_list::foreground())
        else {
            return Ok(());
        };
        let place = installed.iter().position(|one| *one == current);
        let chosen = neighbour(place.unwrap_or(0), installed.len(), total < 0.0);
        match chosen.and_then(|index| installed.get(index)) {
            Some(following) => language::switch(window, following),
            None => Ok(()),
        }
    }

    /// `None` when only one is installed.
    pub fn current(&self) -> Option<InputLanguage> {
        self.has_choice.get().then(language::current).flatten()
    }
}

/// The place after this one or before it, around the ends of the list.
fn neighbour(place: usize, count: usize, goes_on: bool) -> Option<usize> {
    let step = if goes_on { 1 } else { count.checked_sub(1)? };
    (place + step).checked_rem(count)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageAction {
    /// The place of the language in the list.
    Use(usize),
    OpenSettings,
}

/// The languages to choose from.
pub struct LanguagesView {
    installed: Vec<InputLanguage>,
    current: Option<InputLanguage>,
    /// The window that had the keyboard before this menu.
    window: Option<WindowId>,
    quick: Rc<Quick>,
}

impl LanguagesView {
    pub fn new(quick: Rc<Quick>) -> Self {
        Self {
            installed: language::installed(),
            current: language::current(),
            window: windows_list::foreground(),
            quick,
        }
    }

    fn use_language(&self, index: usize) {
        let (Some(window), Some(chosen)) = (self.window, self.installed.get(index)) else {
            return;
        };
        if let Err(error) = language::switch(window, chosen) {
            eprintln!("ledge: cannot change the language of the keyboard: {error}");
        }
    }
}

impl View for LanguagesView {
    type Action = LanguageAction;

    fn name(&self) -> &'static str {
        "Ledge keyboard languages"
    }

    fn size(&self) -> PanelSize {
        let rows: f32 = self.installed.iter().map(|_| ROW).sum();
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + rows + SEPARATION + ROW,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, LanguageAction>) -> Result<()> {
        let area = self.size().area().inset(PADDING);
        let mut rows = Rows::new(area, 0.0);
        for (index, language) in self.installed.iter().enumerate() {
            let row = rows.row(ROW);
            let is_current = self.current.as_ref() == Some(language);
            let slot = Slot {
                area: row,
                name: &language.name,
                action: LanguageAction::Use(index),
            };
            ui.record_choice(slot, is_current);
            if is_current {
                ui.icon(CHECK, Rect::new(row.x, row.y, GLYPH, ROW))?;
            }
            let words = Rect::new(row.x + GLYPH, row.y, row.width - GLYPH - CODE, ROW);
            ui.text(&language.name, words, TextRole::Label)?;
            let code = Rect::new(row.right() - CODE, row.y, CODE - PADDING, ROW);
            ui.note(&language.code, code, Align::Right)?;
        }
        let line = rows.row(SEPARATION);
        let middle = line.y + line.height / 2.0;
        let line = Rect::new(line.x + PADDING, middle, line.width - 2.0 * PADDING, 1.0);
        ui.canvas.fill(line, 0.0, ui.theme.track);
        let row = rows.row(ROW);
        ui.region(Slot {
            area: row,
            name: SETTINGS,
            action: LanguageAction::OpenSettings,
        });
        ui.icon(GEAR, Rect::new(row.x, row.y, GLYPH, ROW))?;
        let words = Rect::new(row.x + GLYPH, row.y, row.width - GLYPH, ROW);
        ui.text(SETTINGS, words, TextRole::Label)
    }

    fn act(&mut self, action: LanguageAction, gesture: Gesture) -> Response {
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        match action {
            LanguageAction::Use(index) => self.use_language(index),
            LanguageAction::OpenSettings => self.quick.run(Command::Open(SETTINGS_PAGE)),
        }
        Response::Close
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_goes_around_the_languages() {
        assert_eq!(neighbour(0, 3, true), Some(1));
        assert_eq!(neighbour(2, 3, true), Some(0));
        assert_eq!(neighbour(0, 3, false), Some(2));
        assert_eq!(neighbour(0, 0, true), None);
        assert_eq!(neighbour(0, 0, false), None);
    }
}
