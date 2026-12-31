//! The sign of each tool of Ledge, from the icon font of Windows: one family of thin lines everywhere.

use ledge_core::settings::Panel;

pub const fn sign_of(panel: Panel) -> char {
    match panel {
        Panel::Start => '\u{E71D}',
        Panel::Notes => '\u{E70B}',
        Panel::Calendar => '\u{E787}',
        Panel::YourDay => '\u{E706}',
        Panel::Timer => '\u{E916}',
        Panel::Calculator => '\u{E8EF}',
        Panel::Mail => '\u{E715}',
        Panel::Spaces => '\u{E7C4}',
        Panel::Tiling => '\u{F0E2}',
        Panel::AiUsage => '\u{E9D9}',
        Panel::Music => '\u{E8D6}',
        Panel::Phone => '\u{E8EA}',
        Panel::Call => '\u{E717}',
        Panel::Downloads => '\u{E896}',
        Panel::Updates => '\u{E895}',
        Panel::Sound => '\u{E767}',
        Panel::Power => '\u{E7E8}',
        Panel::Notifications => '\u{EA8F}',
        Panel::QuickSettings => '\u{E9E9}',
        Panel::Processor => '\u{E950}',
        Panel::Memory => '\u{EEA0}',
        Panel::Graphics => '\u{F211}',
        Panel::Disks => '\u{EDA2}',
        Panel::Network => '\u{E968}',
        Panel::Look => '\u{E790}',
        Panel::Languages => '\u{E765}',
        _ => '\u{E713}',
    }
}
