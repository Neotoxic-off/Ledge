//! The look: styles, accent, motion, opacity and picture. Cloning it is enough to preview a change and undo it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;

use super::opacity::Opacity;
use super::reader::Reader;
use crate::accent::Accent;
use crate::spring::Motion;
use crate::style::{GalleryStyle, Style, StyleSpec};

choices! {
    /// Something that opens from the bar and can have a style of its own.
    Panel {
        QuickSettings => "Quick settings",
        Sound => "Sound",
        Power => "Power",
        YourDay => "Your day",
        AiUsage => "AI usage",
        Start => "Start",
        Search => "Search",
        Notifications => "Notifications",
        Mail => "Mail",
        Phone => "Phone",
        Notes => "Notes",
        Calendar => "Calendar",
        Clock => "Clock",
        Calculator => "Calculator",
        Timer => "Timer",
        Music => "Music",
        Downloads => "Downloads",
        Call => "Call",
        Spaces => "Spaces",
        Tiling => "Tiling",
        Session => "Session to restore",
        Look => "Look",
        Settings => "Settings",
        Updates => "Updates",
        Processor => "Processor",
        Memory => "Memory",
        Graphics => "Graphics card",
        Disks => "Disks",
        Network => "Network",
        ContextMenu => "Right-click menu",
        AltTab => "Alt+Tab",
        AppMenu => "App menu",
        PillMenu => "Pill menu",
        Languages => "Keyboard languages",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Look {
    pub style: Style,
    /// A style of the gallery, used in place of `style`.
    pub gallery_style: Option<GalleryStyle>,
    /// Panels that do not use the global style.
    pub panel_styles: BTreeMap<Panel, Style>,
    pub accent: Accent,
    pub motion: Motion,
    pub panel_opacity: Opacity,
    /// Drawn behind the panels, under a body no less opaque than [`Opacity::MIN`].
    pub picture: Option<PathBuf>,
}

impl Look {
    #[must_use]
    pub fn panel_style(&self, panel: Panel) -> Style {
        self.panel_styles.get(&panel).copied().unwrap_or(self.style)
    }

    /// The style that draws the controls and the colours to use, for a panel or for the bar.
    #[must_use]
    pub fn spec(&self, panel: Option<Panel>) -> (Style, StyleSpec) {
        let own = panel.and_then(|panel| self.panel_styles.get(&panel));
        match (own, &self.gallery_style) {
            (Some(style), _) => (*style, style.spec()),
            (None, Some(gallery)) => (gallery.base(), gallery.spec()),
            (None, None) => (self.style, self.style.spec()),
        }
    }

    /// Uses a built-in style for a panel, or everywhere when there is none. A panel that gets the style of the others
    /// follows them again.
    pub fn choose(&mut self, panel: Option<Panel>, style: Style) {
        let Some(panel) = panel else {
            self.style = style;
            self.gallery_style = None;
            return;
        };
        if self.gallery_style.is_none() && self.style == style {
            self.panel_styles.remove(&panel);
        } else {
            self.panel_styles.insert(panel, style);
        }
    }

    pub(super) fn read(&mut self, reader: &mut Reader) {
        reader.value("style", &mut self.style);
        reader.value("gallery_style", &mut self.gallery_style);
        reader.map("panel_styles", &mut self.panel_styles);
        reader.value("accent", &mut self.accent);
        reader.value("motion", &mut self.motion);
        reader.value("panel_opacity", &mut self.panel_opacity);
        reader.value("picture", &mut self.picture);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_with_the_common_style_follows_the_others() {
        let mut look = Look::default();
        look.choose(Some(Panel::Mail), Style::Ledger);
        assert_eq!(look.spec(Some(Panel::Mail)).0, Style::Ledger);
        assert_eq!(look.spec(None).0, look.style);
        look.choose(Some(Panel::Mail), look.style);
        look.choose(None, Style::Beacon);
        assert_eq!(look.spec(Some(Panel::Mail)).0, Style::Beacon);
    }

    #[test]
    fn a_panel_can_have_its_own_style() {
        let look = Look {
            style: Style::Hatch,
            panel_styles: BTreeMap::from([(Panel::Mail, Style::Ledger)]),
            ..Look::default()
        };
        assert_eq!(look.panel_style(Panel::Mail), Style::Ledger);
        assert_eq!(look.panel_style(Panel::Notes), Style::Hatch);
    }
}
