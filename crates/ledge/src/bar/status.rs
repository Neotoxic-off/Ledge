//! The pill that shows the state of the PC.

use ledge_win::{
    Result,
    canvas::{Align, Color, Image, Rect},
    language::InputLanguage,
    surface::Surface,
    tray::{TrayButton, TrayKey},
};

use super::{content::PillAction, layout::BAR_HEIGHT};
use crate::{
    features::{PanelKind, TrayItem, Unseen},
    ui::{Slot, TextRole, Ui, draw_icon},
};

const PADDING: f32 = 4.0;
const SLOT: f32 = 36.0;
const SLOT_INSET: f32 = 4.0;
const QUESTION_PADDING: f32 = 16.0;
const PICTURE: f32 = 18.0;
const QUICK_ICON: char = '\u{E713}';
const POWER_ICON: char = '\u{E7E8}';
const BELL: char = '\u{EA8F}';
const QUIET_BELL: char = '\u{E7ED}';
const UNFOLD: char = '\u{E76B}';
const FOLD: char = '\u{E76C}';
/// Shown for a program without a picture.
const UNKNOWN_APP: char = '\u{ECAA}';
/// A screen.
const DESKTOP: char = '\u{E7F4}';
const BADGE: Rect = Rect::new(18.0, 6.0, 16.0, 14.0);
const MOST_COUNTED: usize = 9;
/// The icons that stay visible while the others are folded.
const ALWAYS_SHOWN: usize = 3;

/// What a click on the pill asks for, besides panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusAction {
    ClickTray(TrayKey, TrayButton),
    NextLanguage,
    ShowDesktop,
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
    pub tray: Vec<TrayItem>,
    /// All the tray icons are shown, not only the first ones.
    pub is_tray_open: bool,
    /// `None` when there is no other language to choose.
    pub language: Option<InputLanguage>,
    /// The features that the user turned on.
    pub panels: Vec<PanelSign>,
    pub sound_icon: char,
    /// `None` when the notifications are turned off.
    pub unseen: Option<Unseen>,
}

enum Sign {
    Symbol(char),
    Picture(Option<Image>),
    Word(String),
}

struct Entry {
    action: PillAction,
    name: String,
    sign: Sign,
    badge: Option<String>,
}

impl Entry {
    fn new(action: PillAction, name: &str, sign: Sign) -> Self {
        Self {
            action,
            name: name.to_owned(),
            sign,
            badge: None,
        }
    }

    fn panel(panel: PanelKind, name: &str, symbol: char) -> Self {
        Self::new(PillAction::TogglePanel(panel), name, Sign::Symbol(symbol))
    }

    /// Adds the number of what waits for the user, when something does.
    fn counted(panel: PanelKind, name: &str, symbol: char, count: usize) -> Self {
        if count == 0 {
            return Self::panel(panel, name, symbol);
        }
        let badge = badge_text(count);
        Self {
            badge: Some(badge.clone()),
            ..Self::panel(panel, &format!("{name}, {badge} new"), symbol)
        }
    }
}

impl Status {
    /// From left to right.
    fn entries(&self) -> Vec<Entry> {
        let mut entries = self.tray_entries();
        entries.extend(self.language.as_ref().map(|language| {
            Entry::new(
                PillAction::Status(StatusAction::NextLanguage),
                &format!("Keyboard: {}", language.name),
                Sign::Word(language.code.clone()),
            )
        }));
        entries.extend(self.panels.iter().map(panel_entry));
        entries.push(Entry::panel(PanelKind::Sound, "Sound", self.sound_icon));
        entries.push(Entry::panel(
            PanelKind::QuickSettings,
            "Quick settings",
            QUICK_ICON,
        ));
        entries.extend(self.unseen.map(bell));
        entries.push(Entry::panel(PanelKind::Power, "Power", POWER_ICON));
        entries.push(Entry::new(
            PillAction::Status(StatusAction::ShowDesktop),
            "Show the desktop",
            Sign::Symbol(DESKTOP),
        ));
        entries
    }

    fn tray_entries(&self) -> Vec<Entry> {
        // Folding a single icon would take as much room as showing it.
        let must_fold = self.tray.len() > ALWAYS_SHOWN + 1;
        let shown = if must_fold && !self.is_tray_open {
            ALWAYS_SHOWN
        } else {
            self.tray.len()
        };
        let (icon, name) = if self.is_tray_open {
            (FOLD, "Show fewer icons".to_owned())
        } else {
            (
                UNFOLD,
                format!("Show {} more icons", self.tray.len() - shown),
            )
        };
        let fold = Entry::new(PillAction::ToggleTray, &name, Sign::Symbol(icon));
        let icons = self.tray.iter().take(shown).map(|item| {
            let click = StatusAction::ClickTray(item.key, TrayButton::Left);
            let picture = Sign::Picture(item.image.clone());
            Entry::new(PillAction::Status(click), &item.name, picture)
        });
        must_fold.then_some(fold).into_iter().chain(icons).collect()
    }

    pub fn width(&self, surface: &Surface) -> Result<f32> {
        let Some(question) = &self.question else {
            return Ok(self.entries_width());
        };
        let style = TextRole::Strong.style(Color::WHITE, Align::Left);
        let text = surface.measure(question, &style, f32::MAX)?.width;
        Ok(text + 2.0 * QUESTION_PADDING + self.entries_width())
    }

    fn entries_width(&self) -> f32 {
        self.entries().iter().map(|_| SLOT).sum::<f32>() + 2.0 * PADDING
    }

    pub fn draw(&self, ui: &mut Ui<'_, '_, PillAction>, width: f32) -> Result<()> {
        let start = width - self.entries_width();
        if let Some(question) = &self.question {
            draw_question(ui, question, start)?;
        }
        let mut left = start + PADDING;
        for entry in self.entries() {
            draw_entry(ui, &entry, left)?;
            left += SLOT;
        }
        Ok(())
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

fn badge_text(count: usize) -> String {
    if count > MOST_COUNTED {
        format!("{MOST_COUNTED}+")
    } else {
        count.to_string()
    }
}

fn draw_entry(ui: &mut Ui<'_, '_, PillAction>, entry: &Entry, left: f32) -> Result<()> {
    let area = Rect::new(left, SLOT_INSET, SLOT, BAR_HEIGHT - 2.0 * SLOT_INSET);
    ui.region(Slot {
        area,
        name: &entry.name,
        action: entry.action,
    });
    let color = ui.theme.text;
    match &entry.sign {
        Sign::Symbol(icon) => ui.icon(*icon, area)?,
        Sign::Word(word) => {
            let style = TextRole::Strong.style(color, Align::Center);
            ui.canvas.text(word, area, &style)?;
        }
        Sign::Picture(Some(image)) => {
            let top = area.y + (area.height - PICTURE) / 2.0;
            let place = Rect::new(left + (SLOT - PICTURE) / 2.0, top, PICTURE, PICTURE);
            ui.canvas.image(image, place, 1.0);
        }
        Sign::Picture(None) => draw_icon(ui.canvas, UNKNOWN_APP, area, color)?,
    }
    match &entry.badge {
        Some(count) => draw_badge(ui, count, left),
        None => Ok(()),
    }
}

fn draw_badge(ui: &Ui<'_, '_, PillAction>, count: &str, left: f32) -> Result<()> {
    let area = Rect::new(left + BADGE.x, BADGE.y, BADGE.width, BADGE.height);
    ui.canvas.fill(area, area.height / 2.0, ui.theme.accent);
    let style = TextRole::Caption.style(ui.theme.on_accent, Align::Center);
    ui.canvas.text(count, area, &style)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status() -> Status {
        Status {
            question: None,
            tray: Vec::new(),
            is_tray_open: false,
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
        assert_eq!(status().entries_width(), 4.0 * SLOT + 2.0 * PADDING);
    }

    #[test]
    fn extra_tray_icons_are_folded() {
        let icons = |count: u128| (0..count).map(|id| TrayItem::plain(TrayKey::Guid(id)));
        let shown = |count, is_tray_open| {
            let status = Status {
                tray: icons(count).collect(),
                is_tray_open,
                ..status()
            };
            status.tray_entries().len()
        };
        assert_eq!(
            (shown(4, false), shown(6, false), shown(6, true)),
            (4, 4, 7)
        );
    }
}
