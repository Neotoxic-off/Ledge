//! The night light of Windows. No documented call reads or switches it: its state is a value of the
//! registry that Windows follows. Nothing is written unless every record has the known layout.

mod record;

use std::time::{SystemTime, UNIX_EPOCH};

use windows::{
    Win32::System::Registry::RRF_RT_REG_BINARY,
    core::{HSTRING, PCWSTR, h},
};

use crate::{Error, Result, registry};
use record::{Scope, Seconds, State};

const STORE: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current";
const EVERYWHERE: &str = "windows.data.bluelightreduction.bluelightreductionstate";
const ONE_DEVICE: &str = "windows.data.bluelightreduction.bluelightreductionstateperdevice";

/// One place where Windows keeps the state. Recent versions have several.
struct Record {
    key: HSTRING,
    scope: Scope,
    state: State,
}

/// Whether the night light is on now.
///
/// # Errors
/// Fails when this version of Windows keeps the state in an unknown way.
pub fn is_on() -> Result<bool> {
    latest(&records()?)
}

/// Turns the night light on when it is off, and off when it is on.
///
/// # Errors
/// Fails, and changes nothing, when this version of Windows keeps the state in an unknown way.
pub fn toggle() -> Result<()> {
    let records = records()?;
    let wanted = !latest(&records)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(Seconds(0), |time| Seconds(time.as_secs()));
    for Record { key, scope, state } in records {
        let bytes = record::switched(wanted, scope, now, state.written);
        registry::write_binary(PCWSTR(key.as_ptr()), h!("Data"), &bytes)?;
    }
    Ok(())
}

/// Windows does not always write every record: the last one written tells the truth.
fn latest(records: &[Record]) -> Result<bool> {
    records
        .iter()
        .max_by_key(|record| record.state.written)
        .map(|record| record.state.is_on)
        .ok_or(Error::NightLightUnknown)
}

fn records() -> Result<Vec<Record>> {
    let store = HSTRING::from(STORE);
    let mut records = Vec::new();
    for name in registry::subkeys(PCWSTR(store.as_ptr()))? {
        let Some((scope, value)) = subject(&name) else {
            continue;
        };
        let key = HSTRING::from(format!(r"{STORE}\{name}\{value}"));
        let read = registry::read(PCWSTR(key.as_ptr()), h!("Data"), RRF_RT_REG_BINARY)?;
        if let Some(bytes) = read {
            let state = record::parse(&bytes, scope).ok_or(Error::NightLightUnknown)?;
            records.push(Record { key, scope, state });
        }
    }
    Ok(records)
}

/// The key is named after its value, with `default$` or the id of a device before it.
fn subject(key: &str) -> Option<(Scope, &'static str)> {
    let (_, value) = key.split_once('$')?;
    [
        (Scope::Everywhere, EVERYWHERE),
        (Scope::OneDevice, ONE_DEVICE),
    ]
    .into_iter()
    .find(|(_, known)| value.eq_ignore_ascii_case(known))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_state_of_the_night_light_is_looked_at() {
        let subject_of = |prefix: &str, value: &str| subject(&format!("{prefix}${value}"));
        assert_eq!(
            subject_of("default", EVERYWHERE),
            Some((Scope::Everywhere, EVERYWHERE))
        );
        assert_eq!(
            subject_of("{27f9e750}", ONE_DEVICE),
            Some((Scope::OneDevice, ONE_DEVICE))
        );
        let settings = "windows.data.bluelightreduction.settings";
        assert_eq!(subject_of("default", settings), None);
        assert_eq!(subject(EVERYWHERE), None);
    }

    #[test]
    fn the_last_record_written_tells_the_truth() {
        let record = |is_on, written| Record {
            key: HSTRING::new(),
            scope: Scope::Everywhere,
            state: State {
                is_on,
                written: Seconds(written),
            },
        };
        let records = [record(false, 5), record(true, 9), record(false, 7)];
        assert!(matches!(latest(&records), Ok(true)));
        assert!(matches!(latest(&[]), Err(Error::NightLightUnknown)));
    }
}
