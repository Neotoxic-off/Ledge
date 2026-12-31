//! The panels that Start offers, and the switches that hide them.

use ledge_core::settings::{Feature, Settings};

use super::PanelKind;

/// The panels that Start offers.
const TOOLS: [PanelKind; 16] = [
    PanelKind::Notes,
    PanelKind::Calendar,
    PanelKind::YourDay,
    PanelKind::Timer,
    PanelKind::Calculator,
    PanelKind::AiUsage,
    PanelKind::Music,
    PanelKind::Downloads,
    PanelKind::Mail,
    PanelKind::Phone,
    PanelKind::Call,
    PanelKind::Spaces,
    PanelKind::Tiling,
    PanelKind::Updates,
    PanelKind::Look,
    PanelKind::Settings,
];

/// The switch that hides a panel. `None` for a panel that is always there.
const fn feature_of(panel: PanelKind) -> Option<Feature> {
    match panel {
        PanelKind::Start => Some(Feature::Search),
        PanelKind::Notes => Some(Feature::Notes),
        PanelKind::Calendar => Some(Feature::Calendar),
        PanelKind::YourDay => Some(Feature::YourDay),
        PanelKind::Timer => Some(Feature::Timer),
        PanelKind::Calculator => Some(Feature::Calculator),
        PanelKind::AiUsage => Some(Feature::AiUsage),
        PanelKind::Music => Some(Feature::Music),
        PanelKind::Downloads => Some(Feature::Downloads),
        PanelKind::Mail => Some(Feature::Mail),
        PanelKind::Phone => Some(Feature::Phone),
        PanelKind::Call => Some(Feature::Call),
        PanelKind::Notifications => Some(Feature::Notifications),
        PanelKind::Spaces => Some(Feature::Spaces),
        PanelKind::Tiling => Some(Feature::Tiling),
        _ => None,
    }
}

pub fn is_available(panel: PanelKind, settings: &Settings) -> bool {
    feature_of(panel).is_none_or(|feature| settings.feature(feature).is_on())
}

pub fn available_tools(settings: &Settings) -> impl Iterator<Item = PanelKind> {
    TOOLS
        .into_iter()
        .filter(|panel| is_available(*panel, settings))
}

#[cfg(test)]
mod tests {
    use ledge_core::switch::Switch;

    use super::*;

    #[test]
    fn a_feature_that_is_off_has_no_panel() {
        let mut settings = Settings::default();
        assert!(!is_available(PanelKind::AiUsage, &settings));
        settings.set_feature(Feature::Notes, Switch::Off);
        let tools: Vec<PanelKind> = available_tools(&settings).collect();
        assert!(!tools.contains(&PanelKind::Notes));
        assert!(tools.contains(&PanelKind::Settings));
    }
}
