//! Changes a rule one step at a time, as the menu of an app does.

use super::{DesktopNumber, Effects, RuleSize, Share, Sharing, WindowOpacity};
use crate::bounded::Bounded;
use crate::identity::MonitorId;
use crate::switch::Switch;

choices! {
    /// A part of a rule.
    RulePart {
        Tiling => "Tiling",
        Size => "Size",
        Centre => "In the middle",
        Desktop => "Desktop",
        Monitor => "Screen",
        Opacity => "Opacity",
        Pin => "In front",
        Scratchpad => "In the scratchpad",
    }
}

/// The width and the height, in percent.
const SIZES: [(u8, u8); 5] = [(40, 50), (50, 60), (60, 70), (70, 80), (90, 90)];
const OPACITIES: [u8; 6] = [95, 90, 85, 80, 70, 60];
const UNCHANGED: &str = "As usual";

impl Effects {
    /// Goes to the next value of a part. After the last one, the program decides again.
    pub fn step(&mut self, part: RulePart, monitors: &[MonitorId]) {
        match part {
            RulePart::Tiling => self.tiling = after(self.tiling.as_ref(), Sharing::ALL),
            RulePart::Size => self.size = after(self.size.as_ref(), &sizes()),
            RulePart::Centre => self.centre = after(self.centre.as_ref(), &[Switch::On]),
            RulePart::Desktop => {
                let first = DesktopNumber::MIN.get()..=DesktopNumber::MAX.get();
                self.desktop = after(self.desktop.as_ref(), &numbers(first));
            }
            RulePart::Monitor => self.monitor = after(self.monitor.as_ref(), monitors),
            RulePart::Opacity => {
                let all: Vec<WindowOpacity> = numbers(OPACITIES);
                self.opacity = after(self.opacity.as_ref(), &all);
            }
            RulePart::Pin => self.pin = after(self.pin.as_ref(), &[Switch::On]),
            RulePart::Scratchpad => {
                self.scratchpad = after(self.scratchpad.as_ref(), &[Switch::On]);
            }
        }
    }

    /// The value of a part, in words.
    #[must_use]
    pub fn value(&self, part: RulePart, monitors: &[MonitorId]) -> String {
        let of_switch = |switch: Option<Switch>| switch.map(|switch| switch.label().to_owned());
        let value = match part {
            RulePart::Tiling => self.tiling.map(|sharing| sharing.label().to_owned()),
            RulePart::Size => self
                .size
                .map(|size| format!("{} × {} %", size.width.get(), size.height.get())),
            RulePart::Centre => of_switch(self.centre),
            RulePart::Desktop => self.desktop.map(|number| number.get().to_string()),
            RulePart::Monitor => self.monitor.as_ref().map(|name| screen(name, monitors)),
            RulePart::Opacity => self.opacity.map(|opacity| format!("{} %", opacity.get())),
            RulePart::Pin => of_switch(self.pin),
            RulePart::Scratchpad => of_switch(self.scratchpad),
        };
        value.unwrap_or_else(|| UNCHANGED.to_owned())
    }
}

fn screen(name: &MonitorId, monitors: &[MonitorId]) -> String {
    let index = monitors.iter().position(|other| other == name);
    index.map_or_else(
        || "Not connected".to_owned(),
        |index| (index + 1).to_string(),
    )
}

/// A value that is not in the list, written by hand, goes away.
fn after<T: Clone + PartialEq>(current: Option<&T>, all: &[T]) -> Option<T> {
    let next = match current {
        None => 0,
        Some(value) => all.iter().position(|other| other == value)? + 1,
    };
    all.get(next).cloned()
}

fn sizes() -> Vec<RuleSize> {
    let share = |percent| Share::try_from(percent).ok();
    let size = |(width, height)| {
        Some(RuleSize {
            width: share(width)?,
            height: share(height)?,
        })
    };
    SIZES.into_iter().filter_map(size).collect()
}

fn numbers<const MIN: u8, const MAX: u8>(
    all: impl IntoIterator<Item = u8>,
) -> Vec<Bounded<MIN, MAX>> {
    all.into_iter()
        .filter_map(|number| Bounded::try_from(number).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_goes_through_its_values_and_back_to_none() {
        let monitors = [MonitorId("a".to_owned()), MonitorId("b".to_owned())];
        for (part, count) in [
            (RulePart::Tiling, 2),
            (RulePart::Size, SIZES.len()),
            (RulePart::Centre, 1),
            (RulePart::Desktop, 9),
            (RulePart::Monitor, 2),
            (RulePart::Opacity, OPACITIES.len()),
            (RulePart::Pin, 1),
            (RulePart::Scratchpad, 1),
        ] {
            let mut effects = Effects::default();
            for _ in 0..count {
                effects.step(part, &monitors);
                assert_ne!(effects.value(part, &monitors), UNCHANGED, "{part:?}");
            }
            effects.step(part, &monitors);
            assert_eq!(effects, Effects::default(), "{part:?}");
        }
    }

    #[test]
    fn a_screen_has_its_number() {
        let monitors = [MonitorId("a".to_owned()), MonitorId("b".to_owned())];
        let mut effects = Effects {
            monitor: Some(MonitorId("b".to_owned())),
            ..Effects::default()
        };
        assert_eq!(effects.value(RulePart::Monitor, &monitors), "2");
        assert_eq!(effects.value(RulePart::Monitor, &[]), "Not connected");
        effects.step(RulePart::Monitor, &[]);
        assert_eq!(effects.monitor, None);
    }
}
