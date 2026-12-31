//! What the user can switch off, and how some features behave.

use crate::switch::Switch;

choices! {
    /// Something the user can switch off.
    Feature {
        Search => "Start and search",
        Notifications => "Notifications",
        Mail => "Mail",
        Phone => "Phone",
        Notes => "Notes",
        Calendar => "Calendar",
        YourDay => "Your day",
        AiUsage => "AI usage",
        Music => "Music",
        Lyrics => "Lyrics",
        Call => "Discord call",
        Downloads => "Downloads",
        Calculator => "Calculator",
        Timer => "Timer",
        AppVolume => "Volume of each app",
        Tray => "Tray icons",
        Spaces => "Spaces",
        Tiling => "Tiling",
        AutoTiling => "Automatic tiling",
        SmartGaps => "No space around a single window",
        ActiveBorder => "Border around the active window",
        WindowDrag => "Move windows with Win and the mouse",
        PointerFocus => "Focus follows the mouse",
        ContextMenu => "Right-click menu",
        WindowAnimations => "Window animations",
        Pointers => "White pointers",
        AutoHide => "Hide when not used",
        FullScreen => "Step aside in full screen",
        Updates => "Look for new versions",
    }
}

impl Feature {
    /// Off for what needs an account, uses the network or changes the usual look.
    #[must_use]
    pub const fn default_switch(self) -> Switch {
        match self {
            Self::Mail
            | Self::Phone
            | Self::Call
            | Self::Lyrics
            | Self::AiUsage
            | Self::Pointers
            | Self::WindowDrag
            | Self::PointerFocus
            | Self::SmartGaps
            // Both reach into Explorer: the user turns them on knowingly.
            | Self::Tray
            | Self::ContextMenu => Switch::Off,
            _ => Switch::On,
        }
    }
}

choices! {
    #[derive(Default)]
    AltTabStyle {
        #[default]
        Carousel => "Carousel",
        Shelf => "Shelf",
        Index => "Index",
        Atlas => "Atlas",
        Pair => "Pair",
        Column => "Column",
        Glyph => "Glyph",
        /// Leaves Alt+Tab to Windows.
        Windows => "Windows",
    }
}

choices! {
    /// Whether to open the windows of the last session again.
    #[derive(Default)]
    SessionRestore {
        #[default]
        Ask => "Ask",
        Always => "Always",
        Never => "Never",
    }
}

choices! {
    /// When the clipboard goes to the phone, and comes from it.
    #[derive(Default)]
    ClipboardSync {
        #[default]
        OnClick => "When I click",
        Automatic => "Automatically",
    }
}
