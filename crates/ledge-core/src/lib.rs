//! Pure logic of Ledge: no I/O outside the stores, no Win32. Clocks and folders are given by the caller.

/// Declares a fieldless enum stored as kebab-case text, with the list of its values and a label for each.
macro_rules! choices {
    ($(#[$meta:meta])* $name:ident { $($(#[$variant_meta:meta])* $variant:ident => $label:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $name { $($(#[$variant_meta])* $variant),+ }

        impl $name {
            /// Every value, in the order to show them.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The name to show.
            #[must_use]
            pub const fn label(self) -> &'static str {
                match self { $(Self::$variant => $label),+ }
            }
        }
    };
}

pub mod accent;
pub mod agenda;
pub mod ai_usage;
pub mod bounded;
pub mod calculator;
pub mod color;
pub mod downloads;
pub mod file_name;
pub mod fraction;
pub mod geometry;
pub mod identity;
pub mod login_code;
pub mod notes;
pub mod schedule;
pub mod search;
pub mod settings;
pub mod shortcuts;
pub mod spaces;
pub mod spring;
pub mod store;
pub mod style;
pub mod switch;
pub mod text;
pub mod tiling;
pub mod timer;
pub mod tokens;
pub mod typography;
pub mod when;
pub mod window_rules;

#[cfg(test)]
mod testing;
