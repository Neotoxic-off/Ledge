//! File names from the network that Windows opens as plain files.

use crate::text::clean_line;

const MAX_UTF16_LENGTH: usize = 200;
/// Allowed by Android, refused by Windows.
const REPLACED: [char; 6] = ['<', '>', '"', '|', '?', '*'];

/// One path component that is neither a device, a stream nor a folder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SafeName(String);

impl SafeName {
    /// Takes the last part of the path the phone gave.
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        let base = raw.rsplit(['/', '\\']).next()?;
        let is_refused = base.is_empty()
            || base.contains(':')
            || clean_line(base, usize::MAX) != base
            || base.ends_with(['.', ' '])
            || base.encode_utf16().count() > MAX_UTF16_LENGTH
            || is_device(base);
        (!is_refused).then(|| Self(base.replace(REPLACED, "_")))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whether Windows opens a device under this name, whatever the extension.
fn is_device(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || is_numbered_port(&stem, "COM")
        || is_numbered_port(&stem, "LPT")
}

fn is_numbered_port(stem: &str, prefix: &str) -> bool {
    let is_digit =
        |character: char| character.is_ascii_digit() || matches!(character, '¹' | '²' | '³');
    stem.strip_prefix(prefix)
        .is_some_and(|number| number.chars().count() == 1 && number.chars().all(is_digit))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use proptest::prelude::*;

    fn parse(raw: &str) -> Option<String> {
        SafeName::parse(raw).map(|name| name.0)
    }

    #[test]
    fn safe_name_keeps_only_the_base_name() {
        for (raw, name) in [
            ("photo.jpg", "photo.jpg"),
            ("../../Startup/run.bat", "run.bat"),
            (r"C:\Windows\a.txt", "a.txt"),
            (r"a/b\c d.tar.gz", "c d.tar.gz"),
            (".profile", ".profile"),
            ("what?.txt", "what_.txt"),
            ("Conference.txt", "Conference.txt"),
            ("COM10", "COM10"),
        ] {
            assert_eq!(parse(raw).as_deref(), Some(name), "{raw}");
        }
    }

    #[test]
    fn safe_name_refuses_names_windows_reads_differently() {
        let long = "a".repeat(MAX_UTF16_LENGTH + 1);
        for raw in [
            "",
            ".",
            "..",
            "a/",
            r"a\..",
            "a.txt:evil",
            "a.txt::$DATA",
            "C:",
            "a\0b",
            "a\nb",
            "CON",
            "nul.txt",
            "NUL .txt",
            "com1",
            "COM¹.log",
            "lpt9.a.b",
            "CONOUT$",
            "a.",
            "a ",
            "gpj\u{202E}exe",
            &long,
        ] {
            assert_eq!(parse(raw), None, "{raw}");
        }
    }

    proptest! {
        #[test]
        fn safe_name_is_always_one_plain_component(raw in any::<String>()) {
            if let Some(name) = parse(&raw) {
                prop_assert_eq!(Path::new(&name).components().count(), 1);
                prop_assert!(!name.contains(['/', '\\', ':']) && name != "." && name != "..");
            }
        }
    }
}
