//! One right-click: the folder, its menu and the command the user chose.

use std::{marker::PhantomData, slice};

use windows::{
    Win32::{
        System::{
            DataExchange::IsClipboardFormatAvailable,
            Ole::{CF_HDROP, IObjectWithSite, OleFlushClipboard, OleInitialize, OleUninitialize},
        },
        UI::Shell::{
            BHID_SFUIObject, Common::ITEMIDLIST, IContextMenu, IShellFolder, SHBindToObject,
            SHCreateShellItemArrayFromIDLists, SHGetDesktopFolder,
        },
    },
    core::Interface,
};

use ledge_hook::protocol::MenuTrigger;

use super::{
    folder::{FolderView, ViewCommand},
    host::FolderMenuRequest,
    item_id::ItemId,
    menu::{CommandId, MenuItem, ShellMenu, SubmenuId},
};
use crate::{
    Result,
    windows_list::{self, WindowId, outer_bounds},
};

/// What the menu is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Files,
    Folder,
}

/// What the user chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Command(CommandId),
    View(ViewCommand),
    /// Puts the copied or cut files into the folder.
    Paste,
}

/// Lives on one thread, which must call `pump_messages` between two requests.
pub struct MenuSession {
    // Dropped in this order: the menu, the folder, then COM itself.
    menu: ShellMenu,
    view: FolderView,
    location: ItemId,
    owner: WindowId,
    at: (i32, i32),
    _apartment: OleApartment,
}

impl MenuSession {
    /// Finds the folder and asks every shell extension for its entries. That part can be slow, so
    /// `on_target` is told first what the menu is about.
    ///
    /// # Errors
    /// Fails when the folder is closed, or when Windows has no menu for the selection.
    pub fn open(request: FolderMenuRequest, on_target: impl FnOnce(Target)) -> Result<Self> {
        let apartment = OleApartment::enter()?;
        let view = FolderView::find(request.view)?;
        let selection = view.selection()?;
        let location = view.location()?;
        let commands = if selection.is_empty() {
            on_target(Target::Folder);
            folder_menu(&location, request.window)
        } else {
            on_target(Target::Files);
            item_menu(&selection)
        }?;
        // Lets an entry such as "New" select the file it makes. Most do without it.
        if let Ok(sited) = commands.cast::<IObjectWithSite>() {
            // SAFETY: the view outlives the menu, which is dropped first.
            let _is_set = unsafe { sited.SetSite(&view.shell) };
        }
        Ok(Self {
            menu: ShellMenu::read(commands)?,
            view,
            location,
            owner: request.window,
            at: position(request),
            _apartment: apartment,
        })
    }

    pub fn entries(&mut self) -> Vec<MenuItem> {
        self.menu.entries()
    }

    pub fn open_submenu(&mut self, submenu: SubmenuId) -> Vec<MenuItem> {
        self.menu.open(submenu)
    }

    /// Runs a command as if it had been chosen in Explorer. It may wait for the user.
    ///
    /// # Errors
    /// Fails when the command refuses, or when the user cancels it.
    pub fn run(&self, choice: Choice) -> Result<()> {
        match choice {
            Choice::Command(command) => self.menu.run(command, self.owner, self.at)?,
            Choice::Paste => self.paste()?,
            Choice::View(command) => {
                // The box that renames a file needs the keyboard.
                windows_list::focus(self.owner)?;
                self.view.run(command)?;
            }
        }
        // Copied files must outlive this thread. Without any, the call does nothing.
        // SAFETY: OLE is started on this thread.
        Ok(unsafe { OleFlushClipboard() }?)
    }

    fn paste(&self) -> Result<()> {
        let commands = if self.location.is_root() {
            item_menu(&[ItemId::desktop_folder()?])
        } else {
            item_menu(slice::from_ref(&self.location))
        }?;
        ShellMenu::read(commands)?.paste(self.owner, self.at)
    }
}

/// Whether files wait in the clipboard.
#[must_use]
pub fn can_paste() -> bool {
    // SAFETY: takes no pointer and only reads.
    unsafe { IsClipboardFormatAvailable(u32::from(CF_HDROP.0)) }.is_ok()
}

/// The menu of files, all from the same folder.
fn item_menu(files: &[ItemId]) -> Result<IContextMenu> {
    let lists: Vec<*const ITEMIDLIST> = files.iter().map(ItemId::as_ptr).collect();
    // SAFETY: every list belongs to `files`, which outlives the call.
    let items = unsafe { SHCreateShellItemArrayFromIDLists(&lists) }?;
    // SAFETY: the identifier is static and the handler returns the interface asked for.
    Ok(unsafe { items.BindToHandler(None, &BHID_SFUIObject) }?)
}

/// The menu of the empty part of a folder.
fn folder_menu(location: &ItemId, owner: WindowId) -> Result<IContextMenu> {
    let folder: IShellFolder = if location.is_root() {
        // SAFETY: takes no argument.
        unsafe { SHGetDesktopFolder() }?
    } else {
        // SAFETY: the list is live; no parent means that it starts at the desktop.
        unsafe { SHBindToObject(None, location.as_ptr(), None) }?
    };
    // SAFETY: the folder returns the interface asked for; a stale owner is accepted.
    Ok(unsafe { folder.CreateViewObject(owner.handle()) }?)
}

fn position(request: FolderMenuRequest) -> (i32, i32) {
    match request.trigger {
        MenuTrigger::Pointer { x, y } => (x, y),
        MenuTrigger::Keyboard => view_corner(request),
    }
}

/// The top left corner of the list of files, in real pixels.
#[must_use]
pub fn view_corner(request: FolderMenuRequest) -> (i32, i32) {
    outer_bounds(request.view)
        .map(|bounds| (bounds.x, bounds.y))
        .unwrap_or_default()
}

/// Files are copied and pasted through OLE, which each thread starts and stops by itself.
struct OleApartment(PhantomData<*const ()>);

impl OleApartment {
    fn enter() -> Result<Self> {
        // SAFETY: matched by the drop below, on the same thread because this value cannot leave it.
        unsafe { OleInitialize(None) }?;
        Ok(Self(PhantomData))
    }
}

impl Drop for OleApartment {
    fn drop(&mut self) {
        // SAFETY: matches the call that made this value.
        unsafe { OleUninitialize() };
    }
}
