//! The web shortcuts of the Start menu. Windows gives an app such as `steam://rungameid/1` a blank page as its
//! icon: the real one is a file that its shortcut names.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use super::AppId;

/// The variables that hold the two folders of the Start menu: of the user, then of the PC.
const FOLDERS: [&str; 2] = ["APPDATA", "ProgramData"];
const START_MENU: &str = r"Microsoft\Windows\Start Menu";
/// Folders further down are not searched: a link to a parent folder would never end.
const DEEPEST: usize = 4;

/// The icon file of the shortcut that opens the address of `app`. `None` for an app that is not an address.
pub(super) fn icon_file(app: &AppId) -> Option<PathBuf> {
    if !app.0.contains("://") {
        return None;
    }
    FOLDERS
        .iter()
        .filter_map(env::var_os)
        .find_map(|folder| find(&Path::new(&folder).join(START_MENU), &app.0, DEEPEST))
}

fn find(folder: &Path, address: &str, deeper: usize) -> Option<PathBuf> {
    // A folder that cannot be read has no shortcut to offer.
    let entries = fs::read_dir(folder).ok()?.flatten();
    entries.map(|entry| entry.path()).find_map(|path| {
        if path.is_dir() {
            find(&path, address, deeper.checked_sub(1)?)
        } else if has_extension(&path, "url") {
            named_icon(&fs::read(&path).ok()?, address)
        } else {
            None
        }
    })
}

/// The icon that `shortcut` names, when it opens `address`.
fn named_icon(shortcut: &[u8], address: &str) -> Option<PathBuf> {
    let text = String::from_utf8_lossy(shortcut);
    let value = |name| text.lines().find_map(|line| line.trim().strip_prefix(name));
    let icon = value("IconFile=").filter(|_| value("URL=") == Some(address))?;
    is_local_icon(icon).then(|| PathBuf::from(icon))
}

/// A shortcut can name any file: opening one on another computer would tell it who the user is.
fn is_local_icon(path: &str) -> bool {
    let is_on_a_drive =
        matches!(path.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic());
    is_on_a_drive && has_extension(Path::new(path), "ico")
}

fn has_extension(path: &Path, wanted: &str) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_gives_its_icon_for_its_own_address_only() {
        let shortcut =
            b"[InternetShortcut]\r\nIconFile=C:\\game.ico\r\nURL=steam://rungameid/12\r\n";
        let icon = Some(PathBuf::from(r"C:\game.ico"));
        assert_eq!(named_icon(shortcut, "steam://rungameid/12"), icon);
        assert_eq!(named_icon(shortcut, "steam://rungameid/1"), None);
        assert_eq!(named_icon(b"", "steam://rungameid/12"), None);
    }

    #[test]
    fn only_icon_files_of_this_pc_are_opened() {
        let cases = [
            (r"D:\Games\one.ICO", true),
            (r"\\server\share\one.ico", false),
            (r"C:\Windows\explorer.exe", false),
            ("one.ico", false),
            ("", false),
        ];
        for (path, expected) in cases {
            assert_eq!(is_local_icon(path), expected, "{path}");
        }
    }

    #[test]
    fn an_app_that_is_not_an_address_has_no_shortcut() {
        let app = AppId("Microsoft.Windows.Explorer".to_owned());
        assert_eq!(icon_file(&app), None);
    }
}
