//! Starting Ledge with Windows, only when the user asks for it.

use std::path::Path;

use windows::{
    Win32::System::Registry::{REG_ROUTINE_FLAGS, RRF_RT_REG_BINARY, RRF_RT_REG_SZ},
    core::{HSTRING, PCWSTR, w},
};

use crate::{Result, apps::command_line, registry};

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where the Startup page of Task Manager stores the user's choice.
const APPROVAL_KEY: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const VALUE_NAME: &str = "Ledge";
/// Set in the first byte of an approval that Task Manager turned off.
const DISABLED_BIT: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Startup {
    Off,
    On,
    /// Ledge asks to start, but the user turned it off in Task Manager.
    DisabledInTaskManager,
}

/// Tells whether Ledge starts with Windows.
///
/// # Errors
/// Fails when the registry cannot be read.
pub fn state() -> Result<Startup> {
    Entry(VALUE_NAME).state()
}

/// Starts `program` with Windows from now on.
///
/// # Errors
/// Fails when the registry cannot be written.
pub fn enable(program: &Path, arguments: &[&str]) -> Result<()> {
    Entry(VALUE_NAME).write(&command_line::with_program(program, arguments))
}

/// Stops starting Ledge with Windows. Does nothing when it was not enabled.
///
/// # Errors
/// Fails when the registry cannot be written.
pub fn disable() -> Result<()> {
    Entry(VALUE_NAME).delete()
}

/// One value of the Run key.
struct Entry<'name>(&'name str);

impl Entry<'_> {
    fn state(&self) -> Result<Startup> {
        if self.read(RUN_KEY, RRF_RT_REG_SZ)?.is_none() {
            return Ok(Startup::Off);
        }
        let approval = self.read(APPROVAL_KEY, RRF_RT_REG_BINARY)?;
        Ok(match approval.as_deref() {
            Some([first, ..]) if first & DISABLED_BIT != 0 => Startup::DisabledInTaskManager,
            _ => Startup::On,
        })
    }

    fn read(&self, key: PCWSTR, kind: REG_ROUTINE_FLAGS) -> Result<Option<Vec<u8>>> {
        registry::read(key, &HSTRING::from(self.0), kind)
    }

    fn write(&self, command: &str) -> Result<()> {
        registry::write_text(RUN_KEY, &HSTRING::from(self.0), command)
    }

    fn delete(&self) -> Result<()> {
        registry::delete_value(RUN_KEY, &HSTRING::from(self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_is_on_after_write_and_off_after_delete() -> Result<()> {
        let entry = Entry("Ledge.Test");
        entry.delete()?;
        assert_eq!(entry.state()?, Startup::Off);
        // The command does nothing if Windows ever runs it.
        entry.write(r#""C:\Ledge.Test\missing.exe""#)?;
        let written = entry.state();
        entry.delete()?;
        entry.delete()?;
        assert_eq!(written?, Startup::On);
        assert_eq!(entry.state()?, Startup::Off);
        Ok(())
    }
}
