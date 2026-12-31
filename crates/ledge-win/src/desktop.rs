//! Shows the desktop, and starts a screen capture.

use windows::Win32::UI::{
    Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT,
        VK_LWIN, VK_RCONTROL, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_S,
    },
    Shell::{FOLDERID_LocalAppData, FOLDERID_System, IShellDispatch4, Shell},
};

use crate::{
    Result,
    apps::{LaunchTarget, launch},
    files::known_folder,
    interop::{create_object, last_error},
    keyboard::{OWN_INPUT, UNASSIGNED_KEY, is_down},
};

const TERMINAL: &str = r"Microsoft\WindowsApps\wt.exe";
const POWERSHELL: &str = r"WindowsPowerShell\v1.0\powershell.exe";

/// Uncovers the desktop, or brings the windows back.
///
/// # Errors
/// Fails when Explorer does not run.
pub fn toggle() -> Result<()> {
    let shell: IShellDispatch4 = create_object(&Shell)?;
    // SAFETY: takes no pointer.
    Ok(unsafe { shell.ToggleDesktop() }?)
}

/// The programs of Windows that look after the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsTool {
    TaskManager,
    Terminal,
    DeviceManager,
    DiskManagement,
    Settings,
}

/// # Errors
/// Fails when Windows does not start it.
pub fn open_tool(tool: WindowsTool) -> Result<()> {
    let system = known_folder(&FOLDERID_System)?;
    let program = match tool {
        WindowsTool::TaskManager => system.join("Taskmgr.exe"),
        WindowsTool::DeviceManager => system.join("devmgmt.msc"),
        WindowsTool::DiskManagement => system.join("diskmgmt.msc"),
        WindowsTool::Terminal => {
            let terminal = known_folder(&FOLDERID_LocalAppData)?.join(TERMINAL);
            // The alias of an app is not a file that can be followed: only its presence is asked.
            if terminal.symlink_metadata().is_ok() {
                terminal
            } else {
                system.join(POWERSHELL)
            }
        }
        WindowsTool::Settings => return launch(LaunchTarget::Link("ms-settings:")),
    };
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

/// The keys that change the meaning of the others.
const MODIFIERS: [VIRTUAL_KEY; 8] = [
    VK_LMENU,
    VK_RMENU,
    VK_LCONTROL,
    VK_RCONTROL,
    VK_LSHIFT,
    VK_RSHIFT,
    VK_LWIN,
    VK_RWIN,
];

/// Presses each key of `struck` in turn while the keys of `held` are down. Those that the user
/// holds, for example for the shortcut that led here, are up meanwhile.
///
/// # Errors
/// Fails when an elevated window has the keyboard.
pub(crate) fn press_shortcut(held: &[VIRTUAL_KEY], struck: &[VIRTUAL_KEY]) -> Result<()> {
    let of_user: Vec<VIRTUAL_KEY> = MODIFIERS.into_iter().filter(|key| is_down(*key)).collect();
    let inputs: Vec<INPUT> = strokes(&of_user, held, struck)
        .into_iter()
        .map(|(code, flags)| key(code, flags))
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

/// The keys in order. Those of the user come down again at the end, with a key that means nothing: a
/// lone modifier would open a menu once it is released.
fn strokes(
    of_user: &[VIRTUAL_KEY],
    held: &[VIRTUAL_KEY],
    struck: &[VIRTUAL_KEY],
) -> Vec<(VIRTUAL_KEY, KEYBD_EVENT_FLAGS)> {
    let down = |code: &VIRTUAL_KEY| (*code, KEYBD_EVENT_FLAGS(0));
    let up = |code: &VIRTUAL_KEY| (*code, KEYEVENTF_KEYUP);
    let press = |code: &VIRTUAL_KEY| [down(code), up(code)];
    let mask: &[VIRTUAL_KEY] = if of_user.is_empty() {
        &[]
    } else {
        &[UNASSIGNED_KEY]
    };
    let free = of_user.iter().map(up);
    let pressed = held
        .iter()
        .map(down)
        .chain(struck.iter().flat_map(press))
        .chain(held.iter().rev().map(up));
    let back = of_user.iter().map(down).chain(mask.iter().flat_map(press));
    free.chain(pressed).chain(back).collect()
}

fn key(code: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    // Without it, Windows takes the arrows for those of the number pad, and right for left.
    let origin = if matches!(code, VK_LEFT | VK_RIGHT | VK_RMENU | VK_RCONTROL) {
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

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: KEYBD_EVENT_FLAGS = KEYBD_EVENT_FLAGS(0);
    const UP: KEYBD_EVENT_FLAGS = KEYEVENTF_KEYUP;

    #[test]
    fn the_keys_of_the_user_are_up_during_a_shortcut() {
        let alone = strokes(&[], &[VK_LWIN], &[VK_LEFT]);
        let shortcut = [
            (VK_LWIN, DOWN),
            (VK_LEFT, DOWN),
            (VK_LEFT, UP),
            (VK_LWIN, UP),
        ];
        assert_eq!(alone, shortcut);
        let with_alt = strokes(&[VK_LMENU], &[VK_LWIN], &[VK_LEFT]);
        assert_eq!(with_alt.first(), Some(&(VK_LMENU, UP)));
        assert_eq!(with_alt[1..5], shortcut);
        let end = [
            (VK_LMENU, DOWN),
            (UNASSIGNED_KEY, DOWN),
            (UNASSIGNED_KEY, UP),
        ];
        assert_eq!(with_alt[5..], end);
    }
}
