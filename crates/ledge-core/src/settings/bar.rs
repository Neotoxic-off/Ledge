//! The bar: its place, and the pills it shows.

use serde::Serialize;

use super::reader::Reader;
use crate::switch::Switch;

choices! {
    /// The side of the screen that holds the bar.
    #[derive(Default)]
    Edge {
        Top => "Top",
        #[default]
        Bottom => "Bottom",
    }
}

choices! {
    /// A pill of the bar, in the default order: the load of the PC, what is live, the apps, then the status. The
    /// last ones are off until the user wants them.
    Module {
        Memory => "Memory",
        Processor => "Processor",
        /// Words for the time of the day, while no music plays.
        Greeting => "Greeting",
        Music => "Music",
        Timer => "Timer",
        Downloads => "Downloads",
        Call => "Call",
        PhoneNotification => "Phone notification",
        LoginCode => "Login code",
        /// The icons that programs put next to the clock.
        Tray => "Tray icons",
        /// One dot for each virtual desktop of Windows.
        Desktops => "Desktops",
        /// Start, search, task view, pinned and running apps.
        Apps => "Apps",
        /// Notes, calendar, timer and the other panels that the user keeps at hand.
        Tools => "Tools",
        /// Network, sound, headphones and battery.
        SystemStatus => "System status",
        Clock => "Clock",
        Graphics => "Graphics card",
        /// The free space of the drive of Windows.
        Disk => "Disk",
        /// How fast the PC receives and sends.
        Network => "Network",
        ShowDesktop => "Show desktop",
    }
}

impl Module {
    /// True for a pill that can have nothing to show.
    #[must_use]
    pub const fn is_temporary(self) -> bool {
        match self {
            Self::Music
            | Self::Timer
            | Self::Downloads
            | Self::Call
            | Self::PhoneNotification
            | Self::LoginCode
            // Gone while music plays.
            | Self::Greeting
            // Gone without icons.
            | Self::Tray
            // Gone with a single desktop.
            | Self::Desktops => true,
            Self::Memory
            | Self::Processor
            | Self::Apps
            | Self::Tools
            | Self::SystemStatus
            | Self::Clock
            | Self::Graphics
            | Self::Disk
            | Self::Network
            | Self::ShowDesktop => false,
        }
    }

    /// True for a pill that a new bar does not have.
    const fn is_extra(self) -> bool {
        matches!(
            self,
            Self::Graphics | Self::Disk | Self::Network | Self::ShowDesktop
        )
    }
}

/// The modules switched on, in order: each one at most once, and at least one that is always visible, because an
/// empty bar could not be repaired with the mouse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct BarModules(Vec<Module>);

impl BarModules {
    /// The bar of a new user.
    pub(super) fn usual() -> Self {
        let all = Module::ALL.iter().copied();
        Self(all.filter(|module| !module.is_extra()).collect())
    }

    #[must_use]
    pub fn as_slice(&self) -> &[Module] {
        &self.0
    }

    #[must_use]
    pub fn switch(&self, module: Module) -> Switch {
        if self.0.contains(&module) {
            Switch::On
        } else {
            Switch::Off
        }
    }

    /// Switches a module on, at the end, or off. The last module that is always visible stays.
    pub fn set_switch(&mut self, module: Module, switch: Switch) {
        let mut modules = self.0.clone();
        modules.retain(|other| *other != module);
        match switch {
            Switch::On if modules.len() == self.0.len() => self.0.push(module),
            Switch::Off if has_visible_module(&modules) => self.0 = modules,
            Switch::On | Switch::Off => {}
        }
    }

    /// Moves a module to a position counted without it. A module that is off does not move.
    pub fn move_to(&mut self, module: Module, position: usize) {
        if let Some(current) = self.0.iter().position(|other| *other == module) {
            self.0.remove(current);
            self.0.insert(position.min(self.0.len()), module);
        }
    }

    pub(super) fn read(&mut self, reader: &mut Reader, field: &str) {
        let mut modules = self.0.clone();
        reader.list(field, &mut modules);
        if has_visible_module(&modules) {
            self.0 = modules;
        } else {
            reader.warn(field, "the bar needs a module that is always visible");
        }
    }
}

fn has_visible_module(modules: &[Module]) -> bool {
    modules.iter().any(|module| !module.is_temporary())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modules_are_moved_and_switched() {
        let mut modules = BarModules(vec![Module::Apps, Module::Clock]);
        modules.set_switch(Module::Music, Switch::On);
        modules.set_switch(Module::Music, Switch::On);
        modules.move_to(Module::Music, 0);
        modules.move_to(Module::Apps, 99);
        modules.move_to(Module::Timer, 0);
        let expected = [Module::Music, Module::Clock, Module::Apps];
        assert_eq!(modules.as_slice(), expected);
        assert_eq!(modules.switch(Module::Timer), Switch::Off);
        assert_eq!(modules.switch(Module::Music), Switch::On);
    }

    #[test]
    fn the_last_visible_module_stays() {
        let mut modules = BarModules(vec![Module::Apps, Module::Clock]);
        modules.set_switch(Module::Timer, Switch::On);
        modules.set_switch(Module::Apps, Switch::Off);
        modules.set_switch(Module::Clock, Switch::Off);
        assert_eq!(modules.as_slice(), [Module::Clock, Module::Timer]);
    }
}
