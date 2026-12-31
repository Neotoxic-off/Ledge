//! Starts apps, files and links without ever going through a shell.

use std::{path::Path, thread};

use windows::{
    Win32::UI::{
        Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
    core::{HSTRING, PCWSTR, init_sta},
};

use super::{AppId, command_line};
use crate::{Error, Result, interop::struct_size};

/// A web page, a page of Windows Settings, or the lists of networks and screens of Windows. Other schemes can start any program.
const LINK_SCHEMES: [&str; 5] = [
    "https://",
    "http://",
    "ms-settings:",
    "ms-availablenetworks:",
    "ms-settings-connectabledevices:",
];
/// Windows runs these through `cmd.exe`, which would interpret their arguments.
const SCRIPT_EXTENSIONS: [&str; 2] = [".bat", ".cmd"];

/// Something the user asked to open.
#[derive(Debug, Clone, Copy)]
pub enum LaunchTarget<'a> {
    App {
        id: &'a AppId,
        arguments: &'a [&'a str],
    },
    /// A program, or a document for its default program. The path must be absolute.
    File {
        path: &'a Path,
        arguments: &'a [&'a str],
    },
    /// An address with one of the known schemes.
    Link(&'a str),
}

/// What `ShellExecuteEx` receives.
#[derive(Debug, PartialEq, Eq)]
struct Request {
    file: HSTRING,
    parameters: HSTRING,
    directory: HSTRING,
}

/// Opens `target`. It can wait for the shell: call it from a worker thread.
///
/// # Errors
/// Fails when the target is refused for safety or when Windows cannot start it.
pub fn launch(target: LaunchTarget<'_>) -> Result<()> {
    let request = prepare(target)?;
    // Shell extensions expect a single-threaded apartment, whatever the caller uses.
    thread::scope(|scope| {
        scope
            .spawn(|| execute(&request))
            .join()
            .unwrap_or(Err(Error::ThreadStopped("launch")))
    })
}

fn prepare(target: LaunchTarget<'_>) -> Result<Request> {
    match target {
        LaunchTarget::App { id, arguments } => Ok(Request {
            file: HSTRING::from(format!(r"shell:AppsFolder\{}", id.0)),
            parameters: HSTRING::from(command_line::join(arguments)),
            directory: HSTRING::new(),
        }),
        LaunchTarget::File { path, arguments } => prepare_file(path, arguments),
        LaunchTarget::Link(address) if is_allowed_link(address) => Ok(Request {
            file: HSTRING::from(address),
            parameters: HSTRING::new(),
            directory: HSTRING::new(),
        }),
        LaunchTarget::Link(address) => Err(Error::TargetRefused(address.to_owned())),
    }
}

fn prepare_file(path: &Path, arguments: &[&str]) -> Result<Request> {
    // The shell would search a relative name, or read it as an address.
    if !path.is_absolute() {
        return Err(Error::TargetRefused(path.display().to_string()));
    }
    if !arguments.is_empty() && is_script(path) {
        return Err(Error::ScriptArguments(path.to_owned()));
    }
    Ok(Request {
        file: HSTRING::from(path),
        parameters: HSTRING::from(command_line::join(arguments)),
        directory: path.parent().map(HSTRING::from).unwrap_or_default(),
    })
}

fn is_allowed_link(address: &str) -> bool {
    LINK_SCHEMES.iter().any(|scheme| {
        address
            .get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    })
}

fn is_script(path: &Path) -> bool {
    let name = path.to_string_lossy().to_ascii_lowercase();
    // Windows ignores trailing dots and spaces in a file name.
    let name = name.trim_end_matches(['.', ' ']);
    SCRIPT_EXTENSIONS
        .iter()
        .any(|extension| name.ends_with(extension))
}

fn execute(request: &Request) -> Result<()> {
    let _apartment = init_sta()?;
    let mut info = SHELLEXECUTEINFOW {
        cbSize: struct_size::<SHELLEXECUTEINFOW>(),
        // This thread ends right after the call, and Ledge shows errors itself.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(request.file.as_ptr()),
        lpParameters: PCWSTR(request.parameters.as_ptr()),
        lpDirectory: PCWSTR(request.directory.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the size is set and every string outlives the call.
    unsafe { ShellExecuteExW(&raw mut info) }?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_and_settings_links_are_accepted() {
        let cases = [
            ("https://example.com", true),
            ("HTTP://example.com", true),
            ("ms-settings:display", true),
            ("ms-availablenetworks:", true),
            ("ms-settings-connectabledevices:devicediscovery", true),
            ("file:///C:/Windows", false),
            ("javascript:alert(1)", false),
            (r"C:\Windows\notepad.exe", false),
            ("https", false),
            ("é", false),
            ("", false),
        ];
        for (address, expected) in cases {
            assert_eq!(
                prepare(LaunchTarget::Link(address)).is_ok(),
                expected,
                "{address}"
            );
        }
    }

    #[test]
    fn relative_paths_and_script_arguments_are_refused() {
        let file = |path, arguments| {
            prepare(LaunchTarget::File {
                path: Path::new(path),
                arguments,
            })
        };
        assert!(matches!(
            file("notepad.exe", &[]),
            Err(Error::TargetRefused(_))
        ));
        assert!(matches!(
            file(r"C:\a.BAT", &["x"]),
            Err(Error::ScriptArguments(_))
        ));
        assert!(matches!(
            file(r"C:\a.cmd. ", &["x"]),
            Err(Error::ScriptArguments(_))
        ));
        assert!(file(r"C:\a.bat", &[]).is_ok());
        assert!(file(r"C:\a.exe", &["x"]).is_ok());
    }

    #[test]
    fn app_is_addressed_through_the_apps_folder() -> Result<()> {
        let request = prepare(LaunchTarget::App {
            id: &AppId("Vendor.App!Main".into()),
            arguments: &["two words"],
        })?;
        assert_eq!(request.file, r"shell:AppsFolder\Vendor.App!Main");
        assert_eq!(request.parameters, "\"two words\"");
        Ok(())
    }

    #[test]
    fn missing_program_is_reported() {
        let missing = LaunchTarget::File {
            path: Path::new(r"C:\Ledge.Test\missing.exe"),
            arguments: &[],
        };
        assert!(matches!(launch(missing), Err(Error::Windows(_))));
    }
}
