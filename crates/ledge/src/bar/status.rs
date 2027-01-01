//! The pill that shows the state of the PC.

use ledge_win::{
    Result,
    canvas::{Align, Color, Rect},
    language::InputLanguage,
    surface::Surface,
    tray::{TrayButton, TrayKey},
};

use super::{
    content::PillAction,
    entry::{Entry, PADDING, SLOT_INSET, Sign, draw_entries, width_of},
    layout::BAR_HEIGHT,
};
use crate::{
    features::{PanelKind, Unseen},
    ui::{Slot, TextRole, Ui},
};

const QUESTION_PADDING: f32 = 16.0;
/// Sliders: the gear stands for the settings of Ledge.
const QUICK_ICON: char = '\u{E9E9}';
const BELL: char = '\u{EA8F}';
const QUIET_BELL: char = '\u{E7ED}';

/// What a click on the pill asks for, besides panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusAction {
    ClickTray(TrayKey, TrayButton),
    /// Takes an icon away from the bar, or puts it back.
    TogglePin(TrayKey),
}

/// A sign that opens the panel of a feature.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelSign {
    pub panel: PanelKind,
    pub subject: String,
    pub symbol: char,
    /// What waits for the user, or 0.
    pub count: usize,
}

impl PanelSign {
    /// Without anything that waits for the user.
    pub fn plain(panel: PanelKind, subject: &str, symbol: char) -> Self {
        Self {
            panel,
            subject: subject.to_owned(),
            symbol,
            count: 0,
        }
    }
}

/// What the pill shows now.
#[derive(Clone, PartialEq)]
pub struct Status {
    /// Asks whether to open the windows of the last session.
    pub question: Option<String>,
    /// `None` when there is no other language to choose.
    pub language: Option<InputLanguage>,
    /// The features that the user turned on.
    pub panels: Vec<PanelSign>,
    pub sound_icon: char,
    /// `None` when the notifications are turned off.
    pub unseen: Option<Unseen>,
}

impl Status {
    /// From left to right.
    fn entries(&self) -> Vec<Entry> {
        let language = self.language.as_ref().map(|language| {
            Entry::new(
                PillAction::TogglePanel(PanelKind::Languages),
                &format!("Keyboard: {}", language.name),
                Sign::Word(language.code.clone()),
            )
        });
        let mut entries: Vec<Entry> = language.into_iter().collect();
        entries.extend(self.panels.iter().map(panel_entry));
        entries.push(Entry::panel(PanelKind::Sound, "Sound", self.sound_icon));
        entries.push(Entry::panel(
            PanelKind::QuickSettings,
            "Quick settings",
            QUICK_ICON,
        ));
        entries.extend(self.unseen.map(bell));
        entries
    }

    pub fn width(&self, surface: &Surface) -> Result<f32> {
        let Some(question) = &self.question else {
            return Ok(width_of(&self.entries()));
        };
        let style = TextRole::Strong.style(Color::WHITE, Align::Left);
        let text = surface.measure(question, &style, f32::MAX)?.width;
        Ok(text + 2.0 * QUESTION_PADDING + width_of(&self.entries()))
    }

    pub fn draw(&self, ui: &mut Ui<'_, '_, PillAction>, width: f32) -> Result<()> {
        let entries = self.entries();
        let start = width - width_of(&entries);
        if let Some(question) = &self.question {
            draw_question(ui, question, start)?;
        }
        draw_entries(ui, &entries, start)
    }
}

fn draw_question(ui: &mut Ui<'_, '_, PillAction>, question: &str, right: f32) -> Result<()> {
    let area = Rect::new(PADDING, 0.0, right - PADDING, BAR_HEIGHT);
    ui.region(Slot {
        area: area.inset(SLOT_INSET),
        name: question,
        action: PillAction::TogglePanel(PanelKind::Session),
    });
    let style = TextRole::Strong.style(ui.theme.accent, Align::Center);
    ui.canvas.text(question, area, &style)
}

fn bell(unseen: Unseen) -> Entry {
    let (icon, name) = if unseen.is_quiet {
        (QUIET_BELL, "Notifications, do not disturb")
    } else {
        (BELL, "Notifications")
    };
    Entry::counted(PanelKind::Notifications, name, icon, unseen.count)
}

fn panel_entry(sign: &PanelSign) -> Entry {
    Entry::counted(sign.panel, &sign.subject, sign.symbol, sign.count)
}

#[cfg(test)]
mod tests {
    use super::{super::entry::SLOT, *};

    fn status() -> Status {
        Status {
            question: None,
            language: None,
            panels: Vec::new(),
            sound_icon: 'a',
            unseen: None,
        }
    }

    #[test]
    fn bell_tells_its_state_in_words() {
        let entry = bell(Unseen {
            count: 12,
            is_quiet: true,
        });
        assert_eq!(entry.name, "Notifications, do not disturb, 9+ new");
        assert_eq!(entry.badge.as_deref(), Some("9+"));
    }

    #[test]
    fn a_feature_that_is_off_has_no_slot() {
        assert_eq!(width_of(&status().entries()), 2.0 * SLOT + 2.0 * PADDING);
    }
}
