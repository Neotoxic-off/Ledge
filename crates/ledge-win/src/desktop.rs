//! Shows the desktop, and starts a screen capture.

use windows::Win32::UI::{
    Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_LEFT, VK_LSHIFT, VK_LWIN, VK_RIGHT, VK_S,
    },
    Shell::{FOLDERID_System, IShellDispatch4, Shell},
};

use crate::{
    Result,
    apps::{LaunchTarget, launch},
    files::known_folder,
    interop::{create_object, last_error},
    keyboard::OWN_INPUT,
};

/// Uncovers the desktop, or brings the windows back.
///
/// # Errors
/// Fails when Explorer does not run.
pub fn toggle() -> Result<()> {
    let shell: IShellDispatch4 = create_object(&Shell)?;
    // SAFETY: takes no pointer.
    Ok(unsafe { shell.ToggleDesktop() }?)
}

/// # Errors
/// Fails when Windows does not start it.
pub fn open_task_manager() -> Result<()> {
    let program = known_folder(&FOLDERID_System)?.join("Taskmgr.exe");
    launch(LaunchTarget::File {
        path: &program,
        arguments: &[],
    })
}

/// Starts the capture tool of Windows with its own shortcut, Win+Shift+S. Its address needs a
/// program that receives the answer, which Ledge does not want.
///
/// # Errors
/// Fails when an elevated window has the keyboard.
pub fn start_snip() -> Result<()> {
    press_shortcut(&[VK_LWIN, VK_LSHIFT], &[VK_S])
}

/// Presses each key of `struck` in turn while the keys of `held` are down.
///
/// # Errors
/// Fails when an elevated window has the keyboard.
pub(crate) fn press_shortcut(held: &[VIRTUAL_KEY], struck: &[VIRTUAL_KEY]) -> Result<()> {
    let down = |code: &VIRTUAL_KEY| key(*code, KEYBD_EVENT_FLAGS(0));
    let up = |code: &VIRTUAL_KEY| key(*code, KEYEVENTF_KEYUP);
    let strokes = struck.iter().flat_map(|code| [down(code), up(code)]);
    let inputs: Vec<INPUT> = held
        .iter()
        .map(down)
        .chain(strokes)
        .chain(held.iter().rev().map(up))
        .collect();
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
    // SAFETY: every input is a keyboard input with its size given.
    let sent = unsafe { SendInput(&inputs, size) };
    if usize::try_from(sent).is_ok_and(|sent| sent == inputs.len()) {
        Ok(())
    } else {
        Err(last_error())
    }
}

fn key(code: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    // Without it, Windows takes the arrows for those of the number pad.
    let origin = if matches!(code, VK_LEFT | VK_RIGHT) {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                dwFlags: flags | origin,
                // For Windows: no shortcut of Ledge takes them.
                dwExtraInfo: OWN_INPUT,
                ..Default::default()
            },
        },
    }
}
