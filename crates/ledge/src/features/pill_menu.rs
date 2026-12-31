//! The menu that a right click opens on a pill: what goes with it, and how to hide it.

use std::rc::Rc;

use ledge_core::{
    settings::{Module, Settings},
    switch::Switch,
};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    desktop::WindowsTool,
};

use super::{Outbox, PanelKind, Request, activity::Activity, tools::is_available};
use crate::{
    bar::{DesktopAction, PillKind},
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
const ADD_SIGN: char = '\u{E710}';
const CLOSE_SIGN: char = '\u{E711}';
const DESKTOPS_SIGN: char = '\u{E7C4}';
const BACK_SIGN: char = '\u{E72B}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillMenuAction {
    Open(PanelKind),
    OpenTool(WindowsTool),
    AddDesktop,
    CloseDesktop,
    ShowDesktops,
    /// Lists what the bar can show and does not.
    ChooseModule,
    AddModule(Module),
    GoBack,
    Hide,
}

impl PillMenuAction {
    const fn label(self) -> &'static str {
        match self {
            Self::Open(PanelKind::Settings) => "Settings of Ledge",
            Self::Open(panel) => panel.label(),
            Self::OpenTool(tool) => tool_name(tool),
            Self::AddDesktop => "New desktop",
            Self::CloseDesktop => "Close this desktop",
            Self::ShowDesktops => "Show every desktop",
            Self::ChooseModule => "Add to the bar",
            Self::AddModule(module) => module.label(),
            Self::GoBack => "Back",
            Self::Hide => "Hide from the bar",
        }
    }

    const fn sign(self) -> char {
        match self {
            Self::Open(panel) => sign_of(panel),
            Self::OpenTool(tool) => tool_sign(tool),
            Self::AddDesktop | Self::ChooseModule | Self::AddModule(_) => ADD_SIGN,
            Self::CloseDesktop => CLOSE_SIGN,
            Self::ShowDesktops => DESKTOPS_SIGN,
            Self::GoBack => BACK_SIGN,
            Self::Hide => HIDE_SIGN,
        }
    }
}

const fn tool_name(tool: WindowsTool) -> &'static str {
    match tool {
        WindowsTool::TaskManager => "Task Manager",
        WindowsTool::Terminal => "Terminal",
        WindowsTool::DeviceManager => "Device Manager",
        WindowsTool::DiskManagement => "Disk Management",
        WindowsTool::Settings => "Settings of Windows",
    }
}

const fn tool_sign(tool: WindowsTool) -> char {
    match tool {
        WindowsTool::TaskManager => '\u{E9D9}',
        WindowsTool::Terminal => '\u{E756}',
        WindowsTool::DeviceManager => '\u{E772}',
        WindowsTool::DiskManagement => '\u{EDA2}',
        WindowsTool::Settings => '\u{E713}',
    }
}

pub struct PillMenuView {
    pill: PillKind,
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
            pill,
            module: pill.module(),
            items: items(pill, &preferences.get()),
            activity,
            preferences,
            outbox,
        }
    }

    fn use_desktops(&self, action: DesktopAction) {
        self.outbox.push(Request::UseDesktops(action));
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
    items.extend(own_items(pill));
    if !hidden_modules(settings).is_empty() {
        items.push(PillMenuAction::ChooseModule);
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

/// What only the menu of this pill does. That of the apps has the tools of Windows.
fn own_items(pill: PillKind) -> Vec<PillMenuAction> {
    match pill {
        PillKind::Memory | PillKind::Processor | PillKind::Graphics => {
            vec![PillMenuAction::OpenTool(WindowsTool::TaskManager)]
        }
        PillKind::Desktops => vec![
            PillMenuAction::AddDesktop,
            PillMenuAction::CloseDesktop,
            PillMenuAction::ShowDesktops,
        ],
        PillKind::Apps => vec![
            PillMenuAction::OpenTool(WindowsTool::Terminal),
            PillMenuAction::OpenTool(WindowsTool::TaskManager),
            PillMenuAction::OpenTool(WindowsTool::DeviceManager),
            PillMenuAction::OpenTool(WindowsTool::DiskManagement),
            PillMenuAction::OpenTool(WindowsTool::Settings),
            PillMenuAction::Open(PanelKind::Power),
        ],
        _ => Vec::new(),
    }
}

/// What the bar can show and does not.
fn hidden_modules(settings: &Settings) -> Vec<Module> {
    let is_hidden = |module: &Module| settings.modules.switch(*module) == Switch::Off;
    Module::ALL.iter().copied().filter(is_hidden).collect()
}

/// Puts a hidden module right after another one.
fn add_after(settings: &mut Settings, added: Module, before: Module) {
    settings.modules.set_switch(added, Switch::On);
    let place = |one: &Module| *one == before;
    if let Some(index) = settings.modules.as_slice().iter().position(place) {
        settings.modules.move_to(added, index + 1);
    }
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
            PillMenuAction::OpenTool(tool) => self.activity.open_tool(tool),
            PillMenuAction::AddDesktop => self.use_desktops(DesktopAction::Add),
            PillMenuAction::CloseDesktop => self.use_desktops(DesktopAction::CloseCurrent),
            PillMenuAction::ShowDesktops => self.use_desktops(DesktopAction::OpenTaskView),
            PillMenuAction::ChooseModule => {
                let hidden = hidden_modules(&self.preferences.get());
                self.items = std::iter::once(PillMenuAction::GoBack)
                    .chain(hidden.into_iter().map(PillMenuAction::AddModule))
                    .collect();
                return Response::Redraw;
            }
            PillMenuAction::GoBack => {
                self.items = items(self.pill, &self.preferences.get());
                return Response::Redraw;
            }
            PillMenuAction::AddModule(added) => {
                let module = self.module;
                self.preferences
                    .change(|settings| add_after(settings, added, module));
            }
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
    fn an_added_module_stands_after_the_pill_of_the_menu() {
        let mut settings = Settings::default();
        settings.modules.set_switch(Module::Memory, Switch::Off);
        assert!(hidden_modules(&settings).contains(&Module::Memory));
        add_after(&mut settings, Module::Memory, Module::Apps);
        let shown = settings.modules.as_slice();
        let place = |module: Module| shown.iter().position(|one| *one == module);
        assert_eq!(
            place(Module::Memory),
            place(Module::Apps).map(|index| index + 1)
        );
        assert!(!hidden_modules(&settings).contains(&Module::Memory));
    }

    #[test]
    fn a_menu_offers_what_goes_with_its_pill() {
        let settings = Settings::default();
        assert_eq!(
            items(PillKind::Processor, &settings),
            [
                PillMenuAction::Open(PanelKind::Processor),
                PillMenuAction::OpenTool(WindowsTool::TaskManager),
                PillMenuAction::ChooseModule,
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
