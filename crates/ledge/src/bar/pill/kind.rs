//! The pills of the bar.

use ledge_core::settings::Module;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillKind {
    Apps,
    Status,
    Clock,
    Music,
    Timer,
    Downloads,
    Call,
    PhoneMessage,
    LoginCode,
}

impl PillKind {
    pub const ALL: [Self; 9] = [
        Self::Music,
        Self::Timer,
        Self::Downloads,
        Self::Call,
        Self::PhoneMessage,
        Self::LoginCode,
        Self::Apps,
        Self::Status,
        Self::Clock,
    ];

    /// What the settings call the pill.
    pub const fn module(self) -> Module {
        match self {
            Self::Apps => Module::Apps,
            Self::Status => Module::SystemStatus,
            Self::Clock => Module::Clock,
            Self::Music => Module::Music,
            Self::Timer => Module::Timer,
            Self::Downloads => Module::Downloads,
            Self::Call => Module::Call,
            Self::PhoneMessage => Module::PhoneNotification,
            Self::LoginCode => Module::LoginCode,
        }
    }

    /// A pill that comes for a moment: screen readers say it at once.
    pub const fn is_news(self) -> bool {
        matches!(self, Self::PhoneMessage | Self::LoginCode)
    }

    /// What screen readers announce.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Apps => "Ledge applications",
            Self::Status => "Ledge status",
            Self::Clock => "Ledge clock",
            Self::Music => "Ledge music",
            Self::Timer => "Ledge timer",
            Self::Downloads => "Ledge downloads",
            Self::Call => "Ledge call",
            Self::PhoneMessage => "Ledge phone message",
            Self::LoginCode => "Ledge login code",
        }
    }
}
