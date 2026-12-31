//! Semantic versions, as far as updates need them.

use std::fmt;

use crate::{Error, Result};

/// Ordered by age: a pre-release comes before its release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    major: u32,
    minor: u32,
    patch: u32,
    stage: Stage,
}

/// Two pre-releases of one version count as equal, because Ledge never offers a pre-release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Stage {
    PreRelease,
    Release,
}

impl Version {
    /// Reads `1.2.3`, `v1.2.3`, `1.2.3-beta.1` or `1.2.3+build`.
    ///
    /// # Errors
    /// When `text` is not a semantic version.
    pub fn parse(text: &str) -> Result<Self> {
        parse(text).ok_or(Error::InvalidInput("the version is not like 1.2.3"))
    }

    pub(super) fn is_pre_release(self) -> bool {
        self.stage == Stage::PreRelease
    }
}

fn parse(text: &str) -> Option<Version> {
    let text = text.strip_prefix('v').unwrap_or(text);
    let without_build = text.split_once('+').map_or(text, |(version, _)| version);
    let (numbers, stage) = match without_build.split_once('-') {
        Some((numbers, _)) => (numbers, Stage::PreRelease),
        None => (without_build, Stage::Release),
    };
    let mut numbers = numbers.split('.').map(parse_number);
    let version = Version {
        major: numbers.next()??,
        minor: numbers.next()??,
        patch: numbers.next()??,
        stage,
    };
    numbers.next().is_none().then_some(version)
}

/// `str::parse` alone would accept a leading `+`.
fn parse_number(digits: &str) -> Option<u32> {
    let has_only_digits = digits.bytes().all(|byte| byte.is_ascii_digit());
    has_only_digits.then(|| digits.parse().ok()).flatten()
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Version;
    use crate::test_http::TestResult;

    #[test]
    fn versions_are_ordered_by_number_not_by_text() -> TestResult {
        let ordered = ["0.9.9", "v0.10.0-beta", "0.10.0+7", "0.10.1", "1.0.0"];
        let versions: Vec<Version> = ordered
            .into_iter()
            .map(Version::parse)
            .collect::<Result<_, _>>()?;
        assert!(versions.is_sorted_by(|older, newer| older < newer));
        Ok(())
    }

    #[test]
    fn parse_refuses_other_shapes() {
        for text in [
            "",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1.+2.3",
            "1.2.4294967296",
            "vv1.2.3",
        ] {
            assert!(Version::parse(text).is_err(), "{text}");
        }
    }

    proptest! {
        #[test]
        fn parse_never_panics(text in r"v?[0-9.+\-a-z]{0,30}|.{0,10}") {
            let _version = Version::parse(&text);
        }
    }
}
