//! Shows the desktop, and starts a screen capture.

use windows::Win32::UI::{
    Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
        VIRTUAL_KEY, VK_LSHIFT, VK_LWIN, VK_S,
    },
    Shell::{FOLDERID_System, IShellDispatch4, Shell},
};

use crate::{
    Result,
    apps::{LaunchTarget, launch},
    files::known_folder,
    interop::{create_object, last_error},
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
    const KEYS: [VIRTUAL_KEY; 3] = [VK_LWIN, VK_LSHIFT, VK_S];
    let pressed = KEYS.map(|code| key(code, KEYBD_EVENT_FLAGS(0)));
    let released = KEYS.map(|code| key(code, KEYEVENTF_KEYUP));
    let inputs: Vec<INPUT> = pressed
        .into_iter()
        .chain(released.into_iter().rev())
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
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
