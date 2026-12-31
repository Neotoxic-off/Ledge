//! Builds a command line that programs split back into the same arguments.

use std::path::Path;

/// Joins arguments with the quoting that `CommandLineToArgvW` undoes.
pub(crate) fn join(arguments: &[&str]) -> String {
    let quoted: Vec<String> = arguments.iter().map(|argument| quote(argument)).collect();
    quoted.join(" ")
}

/// A full command line. A path contains no quote, so it is always wrapped in quotes.
pub(crate) fn with_program(program: &Path, arguments: &[&str]) -> String {
    let command = format!("\"{}\" {}", program.display(), join(arguments));
    command.trim_end().to_owned()
}

fn quote(argument: &str) -> String {
    if !argument.is_empty() && !argument.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return argument.to_owned();
    }
    let mut quoted = String::from('"');
    let mut backslashes = 0_usize;
    for character in argument.chars() {
        match character {
            '\\' => backslashes += 1,
            '"' => {
                // Backslashes before a quote are doubled, and one more escapes the quote.
                quoted.extend(std::iter::repeat_n('\\', backslashes + 1));
                backslashes = 0;
            }
            _ => backslashes = 0,
        }
        quoted.push(character);
    }
    quoted.extend(std::iter::repeat_n('\\', backslashes));
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use windows::{
        Win32::{Foundation::HLOCAL, UI::Shell::CommandLineToArgvW},
        core::{HSTRING, Owned, PWSTR},
    };

    use super::*;

    /// Splits a command line the way programs do.
    fn split(command: &str) -> crate::Result<Vec<String>> {
        let mut count = 0_i32;
        // SAFETY: the command is null-terminated and `count` outlives the call.
        let list = unsafe { CommandLineToArgvW(&HSTRING::from(command), &raw mut count) };
        if list.is_null() {
            return Err(crate::interop::last_error());
        }
        // SAFETY: the caller owns the list, a single block of local memory.
        let _owner = unsafe { Owned::new(HLOCAL(list.cast())) };
        let count = usize::try_from(count).unwrap_or(0);
        // SAFETY: the list holds `count` strings.
        let texts: &[PWSTR] = unsafe { std::slice::from_raw_parts(list, count) };
        Ok(texts
            .iter()
            // SAFETY: every string of the list is null-terminated.
            .map(|text| String::from_utf16_lossy(unsafe { text.as_wide() }))
            .collect())
    }

    #[test]
    fn windows_splits_the_command_back_into_the_same_arguments() -> crate::Result<()> {
        let arguments = [
            "plain",
            "",
            "two words",
            r#"say "hi""#,
            r"C:\folder with space\",
            r#"tail\\" & calc"#,
            "tab\tnewline\n",
        ];
        let command = with_program(Path::new(r"C:\Program Files\a.exe"), &arguments);
        let split = split(&command)?;
        assert_eq!(split[0], r"C:\Program Files\a.exe");
        assert_eq!(split[1..], arguments);
        Ok(())
    }

    #[test]
    fn program_alone_is_only_quoted() {
        assert_eq!(with_program(Path::new(r"C:\a.exe"), &[]), r#""C:\a.exe""#);
    }
}
