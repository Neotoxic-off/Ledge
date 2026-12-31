//! The menu that a right click opens on a pill: what goes with it, and how to hide it.

use std::rc::Rc;

use ledge_core::{
    settings::{Module, Settings},
    switch::Switch,
};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{Outbox, PanelKind, Request, activity::Activity, tools::is_available};
use crate::{
    bar::PillKind,
    panel::{PanelSize, Response, View},
    preferences::Preferences,
    ui::{Gesture, Rows, Slot, TextRole, Ui, sign_of},
};

const WIDTH: f32 = 240.0;
const PADDING: f32 = 12.0;
const ROW: f32 = 32.0;
const GAP: f32 = 4.0;
const GLYPH: f32 = 32.0;
const HIDE_SIGN: char = '\u{ED1A}';
const TASK_MANAGER_SIGN: char = '\u{E9D9}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillMenuAction {
    Open(PanelKind),
    OpenTaskManager,
    Hide,
}

impl PillMenuAction {
    const fn label(self) -> &'static str {
        match self {
            Self::Open(PanelKind::Settings) => "Settings of Ledge",
            Self::Open(panel) => panel.label(),
            Self::OpenTaskManager => "Task Manager",
            Self::Hide => "Hide from the bar",
        }
    }

    const fn sign(self) -> char {
        match self {
            Self::Open(panel) => sign_of(panel),
            Self::OpenTaskManager => TASK_MANAGER_SIGN,
            Self::Hide => HIDE_SIGN,
        }
    }
}

pub struct PillMenuView {
    module: Module,
    items: Vec<PillMenuAction>,
    activity: Rc<Activity>,
    preferences: Rc<Preferences>,
    outbox: Rc<Outbox>,
}

impl PillMenuView {
    pub fn new(
        pill: PillKind,
        activity: Rc<Activity>,
        (preferences, outbox): (Rc<Preferences>, Rc<Outbox>),
    ) -> Self {
        Self {
            module: pill.module(),
            items: items(pill, &preferences.get()),
            activity,
            preferences,
            outbox,
        }
    }
}

/// What the menu of a pill offers. A panel that is switched off is left out.
fn items(pill: PillKind, settings: &Settings) -> Vec<PillMenuAction> {
    let panels: &[PanelKind] = match pill {
        PillKind::Clock => &[PanelKind::Calendar, PanelKind::YourDay, PanelKind::Timer],
        PillKind::Status => &[
            PanelKind::QuickSettings,
            PanelKind::Sound,
            PanelKind::Notifications,
            PanelKind::Power,
        ],
        PillKind::Apps => &[PanelKind::Start, PanelKind::Spaces, PanelKind::Tiling],
        PillKind::Music => &[PanelKind::Music, PanelKind::Sound],
        PillKind::Downloads => &[PanelKind::Downloads],
        PillKind::Timer => &[PanelKind::Timer],
        PillKind::Memory => &[PanelKind::Memory],
        PillKind::Processor => &[PanelKind::Processor],
        PillKind::Graphics => &[PanelKind::Graphics],
        PillKind::Disk => &[PanelKind::Disks],
        PillKind::Network => &[PanelKind::Network],
        _ => &[],
    };
    let mut items: Vec<PillMenuAction> = panels
        .iter()
        .filter(|&&panel| is_available(panel, settings))
        .map(|&panel| PillMenuAction::Open(panel))
        .collect();
    if matches!(
        pill,
        PillKind::Memory | PillKind::Processor | PillKind::Graphics
    ) {
        items.push(PillMenuAction::OpenTaskManager);
    }
    let mut without = settings.modules.clone();
    without.set_switch(pill.module(), Switch::Off);
    // The bar keeps its last visible pill.
    if without != settings.modules {
        items.push(PillMenuAction::Hide);
    }
    items.push(PillMenuAction::Open(PanelKind::Settings));
    items
}

impl View for PillMenuView {
    type Action = PillMenuAction;

    fn name(&self) -> &'static str {
        "Ledge pill menu"
    }

    fn size(&self) -> PanelSize {
        let rows: f32 = self.items.iter().map(|_| ROW + GAP).sum();
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + ROW + rows,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, PillMenuAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), GAP);
        let title = rows.row(ROW);
        let indent = Rect::new(title.x + PADDING, title.y, title.width - PADDING, ROW);
        ui.note(self.module.label(), indent, Align::Left)?;
        for &action in &self.items {
            let area = rows.row(ROW);
            let name = action.label();
            ui.quiet_choice(Slot { area, name, action }, false);
            ui.icon(action.sign(), Rect::new(area.x, area.y, GLYPH, ROW))?;
            let words = Rect::new(area.x + GLYPH, area.y, area.width - GLYPH - GAP, ROW);
            ui.text(name, words, TextRole::Label)?;
        }
        Ok(())
    }

    fn act(&mut self, action: PillMenuAction, gesture: Gesture) -> Response {
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        match action {
            PillMenuAction::Open(panel) => self.outbox.push(Request::Open(panel)),
            PillMenuAction::OpenTaskManager => self.activity.open_task_manager(),
            PillMenuAction::Hide => {
                let module = self.module;
                self.preferences
                    .change(|settings| settings.modules.set_switch(module, Switch::Off));
            }
        }
        Response::Close
    }
}

#[cfg(test)]
mod tests {
    use ledge_core::settings::Feature;

    use super::*;

    #[test]
    fn a_menu_offers_what_goes_with_its_pill() {
        let settings = Settings::default();
        assert_eq!(
            items(PillKind::Processor, &settings),
            [
                PillMenuAction::Open(PanelKind::Processor),
                PillMenuAction::OpenTaskManager,
                PillMenuAction::Hide,
                PillMenuAction::Open(PanelKind::Settings),
            ]
        );
    }

    #[test]
    fn what_is_switched_off_is_left_out() {
        let mut settings = Settings::default();
        settings.set_feature(Feature::Timer, Switch::Off);
        let clock = items(PillKind::Clock, &settings);
        assert!(!clock.contains(&PillMenuAction::Open(PanelKind::Timer)));
        assert!(clock.contains(&PillMenuAction::Open(PanelKind::Calendar)));
    }

    #[test]
    fn the_last_visible_pill_cannot_be_hidden() {
        let mut settings = Settings::default();
        for module in Module::ALL {
            if *module != Module::Clock {
                settings.modules.set_switch(*module, Switch::Off);
            }
        }
        assert!(!items(PillKind::Clock, &settings).contains(&PillMenuAction::Hide));
    }
}
