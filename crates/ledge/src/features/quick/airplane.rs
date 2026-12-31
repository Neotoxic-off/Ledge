//! Airplane mode: turns every radio off, then back on only those that were on.
//!
//! The switch of Windows itself has no documented call. This one is Ledge's own: the airplane of
//! Windows stays off.

use std::path::PathBuf;

use ledge_core::switch::Switch;
use ledge_win::{
    Error, Result,
    radios::{self, RadioName},
};

use crate::kept::Kept;

pub struct Airplane {
    /// The radios to turn back on. Kept on disk: the PC may start again during the flight.
    resting: Kept<Vec<RadioName>>,
}

impl Airplane {
    pub fn new(path: PathBuf) -> Self {
        Self {
            resting: Kept::in_file(path),
        }
    }

    /// `None` when Ledge has nothing to switch: no radio is on, and it turned none off.
    pub fn state(&self) -> Result<Option<Switch>> {
        Ok(describe(&radios::lit()?, &self.resting.get()))
    }

    pub fn toggle(&self) -> Result<()> {
        let lit = radios::lit()?;
        let resting = self.resting.get().clone();
        match describe(&lit, &resting) {
            Some(Switch::On) => {
                radios::turn_on(&resting)?;
                self.resting.change(Vec::clear);
                Ok(())
            }
            Some(Switch::Off) => self.rest(&lit),
            None => Err(Error::NoRadio),
        }
    }

    fn rest(&self, lit: &[RadioName]) -> Result<()> {
        self.resting.change(|resting| *resting = lit.to_vec());
        let outcome = radios::turn_off(lit);
        if outcome.is_err() {
            // All or nothing: a radio that stays on is not an airplane mode.
            radios::turn_on(lit)?;
            self.resting.change(Vec::clear);
        }
        outcome
    }
}

/// A radio that the user turned on again ends the airplane mode.
fn describe(lit: &[RadioName], resting: &[RadioName]) -> Option<Switch> {
    match (lit, resting) {
        ([], []) => None,
        ([], _) => Some(Switch::On),
        _ => Some(Switch::Off),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airplane_mode_is_on_only_while_every_radio_rests() -> serde_json::Result<()> {
        let radio: Vec<RadioName> = serde_json::from_str(r#"["Wi-Fi"]"#)?;
        assert_eq!(describe(&[], &[]), None);
        assert_eq!(describe(&[], &radio), Some(Switch::On));
        assert_eq!(describe(&radio, &[]), Some(Switch::Off));
        assert_eq!(describe(&radio, &radio), Some(Switch::Off));
        Ok(())
    }
}
