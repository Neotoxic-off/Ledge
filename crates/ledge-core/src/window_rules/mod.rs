//! What the user decided for the windows of an app, before they open.

mod editor;
mod place;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

pub use editor::RulePart;
pub use place::{Corner, Step, cascaded, moved, nearest_corner, resized, stepped};

use crate::bounded::Bounded;
use crate::geometry::Rect;
use crate::identity::{AppId, MonitorId};
use crate::switch::Switch;
use crate::text::fold;
use crate::tiling::centred;

/// In percent. A window that cannot be seen would be lost.
pub type WindowOpacity = Bounded<20, 100>;
/// How dark the rest of the screen becomes, in percent. Zero is off.
pub type Dimming = Bounded<0, 80>;
/// A part of the work area, in percent.
pub type Share = Bounded<10, 100>;
/// A virtual desktop, from the left.
pub type DesktopNumber = Bounded<1, 9>;

choices! {
    /// Whether windows share the screen with the others.
    Sharing {
        Float => "Float",
        Tile => "Tile",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleSize {
    pub width: Share,
    pub height: Share,
}

/// What happens to a window. An absent part is left as the program wants it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Effects {
    pub tiling: Option<Sharing>,
    pub size: Option<RuleSize>,
    pub centre: Option<Switch>,
    pub desktop: Option<DesktopNumber>,
    pub monitor: Option<MonitorId>,
    pub opacity: Option<WindowOpacity>,
    pub pin: Option<Switch>,
    pub scratchpad: Option<Switch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowRule {
    /// The app, or only the name of its program, such as `notepad.exe`.
    pub app: AppId,
    /// Words that the title must hold, in any order. Empty for every window of the app.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    pub effects: Effects,
}

impl WindowRule {
    fn is_for(&self, app: &AppId, title: &str) -> bool {
        let folded = fold(title);
        self.is_about(app)
            && fold(&self.title)
                .split_whitespace()
                .all(|word| folded.contains(word))
    }

    fn is_about(&self, app: &AppId) -> bool {
        let program = app.0.rsplit('\\').next().unwrap_or_default();
        self.app.is_same_app(app) || self.app.0.to_lowercase() == program.to_lowercase()
    }
}

impl Effects {
    /// Those of every rule for this window. The first rule wins where two disagree.
    #[must_use]
    pub fn of(rules: &[WindowRule], app: &AppId, title: &str) -> Self {
        rules
            .iter()
            .filter(|rule| rule.is_for(app, title))
            .fold(Self::default(), |known, rule| known.or(&rule.effects))
    }

    fn or(self, other: &Self) -> Self {
        Self {
            tiling: self.tiling.or(other.tiling),
            size: self.size.or(other.size),
            centre: self.centre.or(other.centre),
            desktop: self.desktop.or(other.desktop),
            monitor: self.monitor.or_else(|| other.monitor.clone()),
            opacity: self.opacity.or(other.opacity),
            pin: self.pin.or(other.pin),
            scratchpad: self.scratchpad.or(other.scratchpad),
        }
    }

    /// A window with a size or a place of its own cannot share the screen, unless the user says so.
    #[must_use]
    pub fn sharing(&self) -> Option<Sharing> {
        let has_own_place = self.size.is_some()
            || [self.centre, self.pin, self.scratchpad]
                .into_iter()
                .any(is_wanted);
        self.tiling
            .or_else(|| has_own_place.then_some(Sharing::Float))
    }

    /// Where a window that opens at `current` goes in `area`. `None` when it stays there.
    #[must_use]
    pub fn place(&self, current: Rect, area: Rect) -> Option<Rect> {
        let is_centred = is_wanted(self.centre) || self.monitor.is_some();
        if self.size.is_none() && !is_centred {
            return None;
        }
        let part = |share: Share, length: i32| length.saturating_mul(share.get().into()) / 100;
        let sized = match self.size {
            Some(size) => Rect {
                width: part(size.width, area.width),
                height: part(size.height, area.height),
                ..current
            },
            None => current,
        };
        Some(if is_centred {
            centred(area, (sized.width, sized.height))
        } else {
            place::inside(sized, area)
        })
    }
}

/// True for a switch that a rule turns on.
#[must_use]
pub fn is_wanted(switch: Option<Switch>) -> bool {
    switch.is_some_and(Switch::is_on)
}
