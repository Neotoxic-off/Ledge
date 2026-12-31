//! The pills of the bar.

use ledge_core::settings::Module;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillKind {
    Memory,
    Processor,
    Greeting,
    Tray,
    Desktops,
    Apps,
    Tools,
    Status,
    Clock,
    Music,
    Timer,
    Downloads,
    Call,
    PhoneMessage,
    LoginCode,
    Graphics,
    Disk,
    Network,
    ShowDesktop,
}

impl PillKind {
    pub const ALL: [Self; 19] = [
        Self::Memory,
        Self::Processor,
        Self::Greeting,
        Self::Music,
        Self::Timer,
        Self::Downloads,
        Self::Call,
        Self::PhoneMessage,
        Self::LoginCode,
        Self::Tray,
        Self::Desktops,
        Self::Apps,
        Self::Tools,
        Self::Status,
        Self::Clock,
        Self::Graphics,
        Self::Disk,
        Self::Network,
        Self::ShowDesktop,
    ];

    /// What the settings call the pill.
    pub const fn module(self) -> Module {
        match self {
            Self::Memory => Module::Memory,
            Self::Processor => Module::Processor,
            Self::Greeting => Module::Greeting,
            Self::Tray => Module::Tray,
            Self::Desktops => Module::Desktops,
            Self::Apps => Module::Apps,
            Self::Tools => Module::Tools,
            Self::Status => Module::SystemStatus,
            Self::Clock => Module::Clock,
            Self::Music => Module::Music,
            Self::Timer => Module::Timer,
            Self::Downloads => Module::Downloads,
            Self::Call => Module::Call,
            Self::PhoneMessage => Module::PhoneNotification,
            Self::LoginCode => Module::LoginCode,
            Self::Graphics => Module::Graphics,
            Self::Disk => Module::Disk,
            Self::Network => Module::Network,
            Self::ShowDesktop => Module::ShowDesktop,
        }
    }

    /// These share one island when they stand side by side.
    pub const fn joins(self, before: Self) -> bool {
        self.is_state() && before.is_state()
    }

    /// Tells how the PC is, whatever the user does.
    const fn is_state(self) -> bool {
        matches!(self, Self::Tools | Self::Status | Self::Clock)
    }

    /// A pill that comes for a moment: screen readers say it at once.
    pub const fn is_news(self) -> bool {
        matches!(self, Self::PhoneMessage | Self::LoginCode)
    }

    /// What screen readers announce.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Memory => "Ledge memory",
            Self::Processor => "Ledge processor",
            Self::Greeting => "Ledge greeting",
            Self::Tray => "Ledge tray icons",
            Self::Desktops => "Ledge desktops",
            Self::Apps => "Ledge applications",
            Self::Tools => "Ledge tools",
            Self::Status => "Ledge status",
            Self::Clock => "Ledge clock",
            Self::Music => "Ledge music",
            Self::Timer => "Ledge timer",
            Self::Downloads => "Ledge downloads",
            Self::Call => "Ledge call",
            Self::PhoneMessage => "Ledge phone message",
            Self::LoginCode => "Ledge login code",
            Self::Graphics => "Ledge graphics card",
            Self::Disk => "Ledge disk",
            Self::Network => "Ledge network",
            Self::ShowDesktop => "Ledge show desktop",
        }
    }
}
