//! Opens a file with an app that the user chose.

use std::path::Path;

use windows::{
    Win32::UI::Shell::{
        ApplicationActivationManager, IApplicationActivationManager, IShellItem, IShellItemArray,
        SHCreateItemFromParsingName, SHCreateShellItemArrayFromShellItem,
    },
    core::{HSTRING, PCWSTR},
};

use super::{AppId, LaunchTarget, launch};
use crate::{Error, Result, interop::create_object};

/// How an app receives a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opener<'a> {
    Program(&'a Path),
    /// An app of the Store takes files through Windows only.
    Packaged,
    Shortcut,
}

/// Opens `file` with `app`, which is the path of a program or the identity of an app. It can wait
/// for the shell: call it from a worker thread.
///
/// # Errors
/// Fails when the file has no absolute path in Unicode, or when Windows cannot start the app.
pub fn open_with(app: &AppId, file: &Path) -> Result<()> {
    let refused = || Error::TargetRefused(file.display().to_string());
    let name = file
        .to_str()
        .filter(|_| file.is_absolute())
        .ok_or_else(refused)?;
    match opener(app) {
        Opener::Program(path) => launch(LaunchTarget::File {
            path,
            arguments: &[name],
        }),
        Opener::Packaged => activate(app, file),
        Opener::Shortcut => launch(LaunchTarget::App {
            id: app,
            arguments: &[name],
        }),
    }
}

fn opener(app: &AppId) -> Opener<'_> {
    let program = Path::new(&app.0);
    if program.is_absolute() {
        Opener::Program(program)
    } else if app.0.contains('!') {
        Opener::Packaged
    } else {
        Opener::Shortcut
    }
}

fn activate(app: &AppId, file: &Path) -> Result<()> {
    let manager: IApplicationActivationManager = create_object(&ApplicationActivationManager)?;
    // SAFETY: the path outlives the call and COM is started.
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(file), None) }?;
    // SAFETY: the item is live.
    let items: IShellItemArray = unsafe { SHCreateShellItemArrayFromShellItem(&item) }?;
    let id = HSTRING::from(&app.0);
    // SAFETY: every parameter outlives the call; a null verb means the usual one.
    unsafe { manager.ActivateForFile(&id, &items, PCWSTR::null()) }?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_app_receives_files_its_own_way() {
        let program = AppId(r"C:\Tools\editor.exe".into());
        let path = Path::new(r"C:\Tools\editor.exe");
        assert_eq!(opener(&program), Opener::Program(path));
        assert_eq!(opener(&AppId("Vendor.App!Main".into())), Opener::Packaged);
        assert_eq!(opener(&AppId("Vendor.Editor".into())), Opener::Shortcut);
    }

    #[test]
    fn a_relative_file_is_refused() {
        let app = AppId("Vendor.App!Main".into());
        let outcome = open_with(&app, Path::new("notes.txt"));
        assert!(matches!(outcome, Err(Error::TargetRefused(_))));
    }
}
