//! Reads the entries of a shell menu, and runs the one the user chose.

use std::ptr;

use windows::{
    Win32::{
        Foundation::{LPARAM, POINT, WPARAM},
        Graphics::Gdi::HBITMAP,
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_SHIFT},
            Shell::{
                CMF_CANRENAME, CMF_NORMAL, CMIC_MASK_CONTROL_DOWN, CMIC_MASK_PTINVOKE,
                CMIC_MASK_SHIFT_DOWN, CMINVOKECOMMANDINFO, CMINVOKECOMMANDINFOEX, GCS_VERBW,
                IContextMenu, IContextMenu2, IContextMenu3, SEE_MASK_ASYNCOK, SEE_MASK_UNICODE,
            },
            WindowsAndMessaging::{
                CreatePopupMenu, GetMenuItemCount, GetMenuItemInfoW, HBMMENU_CALLBACK,
                HBMMENU_POPUP_MINIMIZE, HMENU, MENUITEMINFOW, MFS_CHECKED, MFS_DISABLED,
                MFT_SEPARATOR, MIIM_BITMAP, MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_STRING,
                MIIM_SUBMENU, SW_SHOWNORMAL, WM_INITMENUPOPUP,
            },
        },
    },
    core::{Interface, Owned, PCSTR, PCWSTR, PSTR, PWSTR, s, w},
};

use crate::{
    Result,
    apps::{Icon, pixels::from_bitmap},
    interop::{struct_size, text_until_zero},
    windows_list::WindowId,
};

const FIRST_COMMAND: u32 = 1;
const LAST_COMMAND: u32 = 0x7FFF;
const TEXT_CAPACITY: usize = 512;
const VERB_CAPACITY: usize = 128;
/// No real menu is longer: it protects Ledge from a broken extension.
const MAX_ENTRIES: i32 = 200;

/// A command of the menu it was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandId(pub u32);

/// A submenu of the menu it was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubmenuId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryState {
    Enabled,
    Checked,
    Disabled,
}

/// What choosing an entry does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Run(CommandId),
    Open(SubmenuId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    /// As its program wrote it: `&` before the access key, a tab before the shortcut.
    pub text: String,
    /// The name that programs use for the command, such as `copy`. Often missing.
    pub verb: Option<String>,
    pub icon: Option<Icon>,
    pub state: EntryState,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    Entry(MenuEntry),
    Separator,
}

pub(super) struct ShellMenu {
    commands: IContextMenu,
    menu: Owned<HMENU>,
    /// The submenus met so far, with their position in their parent.
    submenus: Vec<(HMENU, u32)>,
}

impl ShellMenu {
    /// Asks every extension for its entries. This is the slow part.
    pub(super) fn read(commands: IContextMenu) -> Result<Self> {
        // SAFETY: takes no argument.
        let menu = unsafe { CreatePopupMenu() }?;
        // SAFETY: the menu was just created and nothing else owns it.
        let menu = unsafe { Owned::new(menu) };
        let flags = CMF_NORMAL | CMF_CANRENAME;
        // SAFETY: the menu is live and empty.
        unsafe { commands.QueryContextMenu(*menu, 0, FIRST_COMMAND, LAST_COMMAND, flags) }.ok()?;
        Ok(Self {
            commands,
            menu,
            submenus: Vec::new(),
        })
    }

    pub(super) fn entries(&mut self) -> Vec<MenuItem> {
        self.entries_of(*self.menu)
    }

    /// The entries of a submenu. Its program fills it now.
    pub(super) fn open(&mut self, submenu: SubmenuId) -> Vec<MenuItem> {
        let Some(&(menu, position)) = self.submenus.get(submenu.0) else {
            return Vec::new();
        };
        self.announce(menu, position);
        self.entries_of(menu)
    }

    /// Runs a command, for the window that `owner` designates.
    pub(super) fn run(&self, command: CommandId, owner: WindowId, at: (i32, i32)) -> Result<()> {
        let offset = usize::try_from(command.0.saturating_sub(FIRST_COMMAND)).unwrap_or(0);
        self.invoke(
            PCSTR(ptr::without_provenance(offset)),
            PCWSTR(ptr::without_provenance(offset)),
            (owner, at),
        )
    }

    pub(super) fn paste(&self, owner: WindowId, at: (i32, i32)) -> Result<()> {
        self.invoke(s!("paste"), w!("paste"), (owner, at))
    }

    /// A verb is a name, or the position of a command in place of the pointer.
    fn invoke(&self, verb: PCSTR, wide: PCWSTR, place: (WindowId, (i32, i32))) -> Result<()> {
        let (owner, (x, y)) = place;
        let info = CMINVOKECOMMANDINFOEX {
            cbSize: struct_size::<CMINVOKECOMMANDINFOEX>(),
            fMask: SEE_MASK_UNICODE | SEE_MASK_ASYNCOK | CMIC_MASK_PTINVOKE | held_keys(),
            hwnd: owner.handle(),
            lpVerb: verb,
            lpVerbW: wide,
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: POINT { x, y },
            ..Default::default()
        };
        // SAFETY: `info` outlives the call, and its size says that it is the extended form.
        unsafe {
            self.commands
                .InvokeCommand((&raw const info).cast::<CMINVOKECOMMANDINFO>())
        }?;
        Ok(())
    }

    /// Tells the program of a submenu that it is about to be shown.
    fn announce(&self, menu: HMENU, position: u32) {
        let menu = WPARAM(menu.0.expose_provenance());
        let position = LPARAM(isize::try_from(position).unwrap_or(0));
        // An extension without submenus refuses the message, which is harmless.
        if let Ok(commands) = self.commands.cast::<IContextMenu3>() {
            // SAFETY: the menu is live and belongs to this menu.
            let _handled =
                unsafe { commands.HandleMenuMsg2(WM_INITMENUPOPUP, menu, position, None) };
        } else if let Ok(commands) = self.commands.cast::<IContextMenu2>() {
            // SAFETY: as above.
            let _handled = unsafe { commands.HandleMenuMsg(WM_INITMENUPOPUP, menu, position) };
        }
    }

    fn entries_of(&mut self, menu: HMENU) -> Vec<MenuItem> {
        // SAFETY: a stale menu makes the call return -1.
        let count = unsafe { GetMenuItemCount(Some(menu)) }.clamp(0, MAX_ENTRIES);
        (0..count.cast_unsigned())
            .filter_map(|position| self.entry(menu, position))
            .collect()
    }

    fn entry(&mut self, menu: HMENU, position: u32) -> Option<MenuItem> {
        let mut text = [0_u16; TEXT_CAPACITY];
        let mut info = MENUITEMINFOW {
            cbSize: struct_size::<MENUITEMINFOW>(),
            fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING | MIIM_BITMAP,
            dwTypeData: PWSTR(text.as_mut_ptr()),
            cch: u32::try_from(TEXT_CAPACITY).unwrap_or(0),
            ..Default::default()
        };
        // SAFETY: `info` and the buffer it names outlive the call, which receives their sizes.
        unsafe { GetMenuItemInfoW(menu, position, true, &raw mut info) }.ok()?;
        if info.fType.contains(MFT_SEPARATOR) {
            return Some(MenuItem::Separator);
        }
        let outcome = self.outcome(&info, position)?;
        let verb = match outcome {
            Outcome::Run(command) => self.verb(command),
            Outcome::Open(_) => None,
        };
        let text = Some(text_until_zero(&text))
            .filter(|text| !text.trim().is_empty())
            // An entry that its program draws by itself has no text.
            .or_else(|| verb.clone())?;
        Some(MenuItem::Entry(MenuEntry {
            text,
            verb,
            icon: icon_of(info.hbmpItem),
            state: state_of(&info),
            outcome,
        }))
    }

    fn outcome(&mut self, info: &MENUITEMINFOW, position: u32) -> Option<Outcome> {
        if !info.hSubMenu.is_invalid() {
            self.submenus.push((info.hSubMenu, position));
            return Some(Outcome::Open(SubmenuId(self.submenus.len() - 1)));
        }
        (FIRST_COMMAND..=LAST_COMMAND)
            .contains(&info.wID)
            .then_some(Outcome::Run(CommandId(info.wID)))
    }

    fn verb(&self, command: CommandId) -> Option<String> {
        let mut buffer = [0_u16; VERB_CAPACITY];
        let offset = usize::try_from(command.0.saturating_sub(FIRST_COMMAND)).ok()?;
        let destination = PSTR(buffer.as_mut_ptr().cast::<u8>());
        // One unit less, so that the text always ends with a zero.
        let capacity = u32::try_from(VERB_CAPACITY - 1).ok()?;
        // SAFETY: this kind of text is written as UTF-16, whatever the type of the pointer says,
        // and the buffer holds `capacity` units.
        unsafe {
            self.commands
                .GetCommandString(offset, GCS_VERBW, None, destination, capacity)
        }
        .ok()?;
        Some(text_until_zero(&buffer)).filter(|verb| !verb.is_empty())
    }
}

fn state_of(info: &MENUITEMINFOW) -> EntryState {
    if info.fState.0 & MFS_DISABLED.0 != 0 {
        EntryState::Disabled
    } else if info.fState.contains(MFS_CHECKED) {
        EntryState::Checked
    } else {
        EntryState::Enabled
    }
}

fn icon_of(bitmap: HBITMAP) -> Option<Icon> {
    // Small values are not bitmaps but signs that Windows draws by itself.
    let is_sign = bitmap == HBMMENU_CALLBACK || bitmap.0 <= HBMMENU_POPUP_MINIMIZE.0;
    if is_sign {
        return None;
    }
    from_bitmap(bitmap).ok()
}

/// The modifiers that some commands look at, such as Shift with Delete.
fn held_keys() -> u32 {
    [
        (VK_SHIFT, CMIC_MASK_SHIFT_DOWN),
        (VK_CONTROL, CMIC_MASK_CONTROL_DOWN),
    ]
    .into_iter()
    .filter(|&(key, _)| is_down(key))
    .fold(0, |mask, (_, flag)| mask | flag)
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: takes no pointer and only reads.
    unsafe { GetAsyncKeyState(i32::from(key.0)) }.is_negative()
}
