//! Finds the icon of an app, a file or a window.

use std::{path::Path, ptr};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, SIZE, WPARAM},
        UI::{
            Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
            WindowsAndMessaging::{
                GCLP_HICON, GCLP_HICONSM, GetClassLongPtrW, HICON, ICON_BIG, ICON_SMALL2,
                SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETICON,
            },
        },
    },
    core::{HSTRING, Owned},
};

use super::{
    AppId, Icon,
    pixels::{from_bitmap, from_icon},
    shortcut,
};
use crate::{
    Error, Result,
    interop::ensure_com,
    windows_list::{WindowId, WindowInfo},
};

/// A window that does not answer in this time shows the icon of its program instead.
const ANSWER_TIMEOUT_MS: u32 = 100;

/// The side of a square icon, in real pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IconSize(pub u32);

/// The icon of an installed app.
///
/// # Errors
/// Fails when the app is not installed.
pub fn app_icon(app: &AppId, size: IconSize) -> Result<Icon> {
    // The icon file may be gone: Windows then answers with its own picture.
    if let Some(icon) = shortcut::icon_file(app).and_then(|path| file_icon(&path, size).ok()) {
        return Ok(icon);
    }
    shell_icon(&HSTRING::from(format!(r"shell:AppsFolder\{}", app.0)), size)
}

/// The icon of a file, a folder or a program.
///
/// # Errors
/// Fails when the file does not exist.
pub fn file_icon(path: &Path, size: IconSize) -> Result<Icon> {
    shell_icon(&HSTRING::from(path), size)
}

/// The icon of the app of a window, or the one the window shows when Windows does not know the app. A window
/// often has only a small icon, which would be blurred at the size of the bar.
///
/// # Errors
/// Fails when neither the window nor its app has an icon.
pub fn window_icon(window: &WindowInfo, size: IconSize) -> Result<Icon> {
    let of_app = || app_icon(window.app.as_ref()?, size).ok();
    let of_program = || file_icon(window.program.as_ref()?, size).ok();
    if let Some(icon) = of_app().or_else(of_program) {
        return Ok(icon);
    }
    from_icon(own_icon(window.id).ok_or(Error::NoIcon)?, size)
}

fn shell_icon(name: &HSTRING, size: IconSize) -> Result<Icon> {
    ensure_com()?;
    let edge = i32::try_from(size.0).map_err(|_| Error::NoIcon)?;
    // SAFETY: the name is null-terminated and COM is started.
    let item: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(name, None) }?;
    // SAFETY: takes no pointer.
    let bitmap = unsafe { item.GetImage(SIZE { cx: edge, cy: edge }, SIIGBF_ICONONLY) }?;
    // SAFETY: the caller owns the bitmap returned by GetImage.
    let bitmap = unsafe { Owned::new(bitmap) };
    Ok(from_bitmap(*bitmap)?.without_frame())
}

/// The icon belongs to the window: it must not be destroyed.
fn own_icon(window: WindowId) -> Option<HICON> {
    let handle = window.handle();
    [ICON_BIG, ICON_SMALL2]
        .into_iter()
        .find_map(|kind| ask_icon(handle, kind))
        .or_else(|| {
            [GCLP_HICON, GCLP_HICONSM].into_iter().find_map(|index| {
                // SAFETY: accepts any handle and only reads.
                icon_from(unsafe { GetClassLongPtrW(handle, index) })
            })
        })
}

fn ask_icon(window: HWND, kind: u32) -> Option<HICON> {
    let mut answer = 0_usize;
    let kind = WPARAM(usize::try_from(kind).ok()?);
    // SAFETY: WM_GETICON carries no pointer and `answer` outlives the call.
    unsafe {
        SendMessageTimeoutW(
            window,
            WM_GETICON,
            kind,
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            ANSWER_TIMEOUT_MS,
            Some(&raw mut answer),
        )
    };
    icon_from(answer)
}

fn icon_from(value: usize) -> Option<HICON> {
    (value != 0).then(|| HICON(ptr::with_exposed_provenance_mut(value)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows_list;

    fn is_premultiplied(icon: &Icon) -> bool {
        let (pixels, _) = icon.pixels.as_chunks::<4>();
        pixels
            .iter()
            .all(|[blue, green, red, alpha]| blue.max(green).max(red) <= alpha)
    }

    #[test]
    fn shell_icons_are_premultiplied_at_every_size() -> Result<()> {
        for edge in [16, 32, 48, 256] {
            for path in [r"C:\Windows\explorer.exe", r"C:\Windows"] {
                let icon = file_icon(Path::new(path), IconSize(edge))?;
                assert_eq!((icon.width, icon.height), (edge, edge), "{path}");
                assert!(is_premultiplied(&icon), "{path} {edge}");
            }
        }
        Ok(())
    }

    #[test]
    fn missing_file_has_no_icon() {
        assert!(file_icon(Path::new(r"C:\Ledge.Test\missing.exe"), IconSize(32)).is_err());
    }

    #[test]
    fn open_windows_have_premultiplied_icons() -> Result<()> {
        for window in windows_list::list()? {
            // A window may close, or belong to a program without an icon.
            if let Ok(icon) = window_icon(&window, IconSize(32)) {
                assert!(is_premultiplied(&icon));
            }
        }
        Ok(())
    }
}
