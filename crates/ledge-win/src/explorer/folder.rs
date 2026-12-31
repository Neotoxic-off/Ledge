//! The folder that a window of Explorer shows, read and changed through its automation objects.

use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Storage::EnhancedStorage::{
            PKEY_DateModified, PKEY_ItemNameDisplay, PKEY_ItemTypeText, PKEY_Size,
        },
        System::{
            Com::{IDispatch, IServiceProvider},
            Variant::VARIANT,
        },
        UI::Shell::{
            CSIDL_DESKTOP, FOLDERVIEWMODE, FVM_CONTENT, FVM_DETAILS, FVM_ICON, FVM_LIST,
            FVM_SMALLICON, FVM_TILE, IFolderView2, IPersistFolder2, IShellBrowser, IShellItemArray,
            IShellView, IShellWindows, SHGetIDListFromObject, SID_STopLevelBrowser, SORT_ASCENDING,
            SORT_DESCENDING, SORTCOLUMN, SVGIO_SELECTION, SVSI_EDIT, SWC_DESKTOP,
            SWFO_NEEDDISPATCH, ShellWindows,
        },
    },
    core::Interface,
};

use super::item_id::ItemId;
use crate::{Error, Result, interop::create_object, windows_list::WindowId};

/// Reading each file takes three calls to Explorer: beyond this the menu would be slow.
const MAX_SELECTION: usize = 500;

/// What the view itself does, whatever its files are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewCommand {
    Refresh,
    Show(Layout),
    /// Sorts by this column; a second time reverses the order.
    Sort(SortKey),
    /// Starts to rename the focused file, in place.
    Rename,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    LargeIcons,
    MediumIcons,
    SmallIcons,
    List,
    Details,
    Tiles,
    Content,
}

impl Layout {
    /// The mode of the view and the size of its icons.
    const fn mode(self) -> (FOLDERVIEWMODE, i32) {
        match self {
            Self::LargeIcons => (FVM_ICON, 96),
            Self::MediumIcons => (FVM_ICON, 48),
            Self::SmallIcons => (FVM_SMALLICON, 16),
            Self::List => (FVM_LIST, 16),
            Self::Details => (FVM_DETAILS, 16),
            Self::Tiles => (FVM_TILE, 48),
            Self::Content => (FVM_CONTENT, 32),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    DateModified,
    Kind,
    Size,
}

impl SortKey {
    const fn property(self) -> PROPERTYKEY {
        match self {
            Self::Name => PKEY_ItemNameDisplay,
            Self::DateModified => PKEY_DateModified,
            Self::Kind => PKEY_ItemTypeText,
            Self::Size => PKEY_Size,
        }
    }
}

pub(super) struct FolderView {
    pub(super) shell: IShellView,
    folder: IFolderView2,
}

impl FolderView {
    /// Finds the folder shown by a view of Explorer, on the desktop or in a window.
    pub(super) fn find(view: WindowId) -> Result<Self> {
        let windows: IShellWindows = create_object(&ShellWindows)?;
        let shell = all_views(&windows)?
            .find(|shell| {
                // SAFETY: the view is live; a closed one makes the call fail.
                unsafe { shell.GetWindow() }.is_ok_and(|window| window == view.handle())
            })
            .ok_or(Error::NoFolderView)?;
        let folder = shell.cast()?;
        Ok(Self { shell, folder })
    }

    /// The selected files, none when the menu is the one of the folder itself.
    pub(super) fn selection(&self) -> Result<Vec<ItemId>> {
        // SAFETY: takes no pointer.
        let selected = unsafe { self.folder.ItemCount(SVGIO_SELECTION) }?;
        match usize::try_from(selected).unwrap_or(0) {
            0 => return Ok(Vec::new()),
            1..=MAX_SELECTION => {}
            too_many => return Err(Error::SelectionTooLarge(too_many)),
        }
        // SAFETY: the view returns the interface that `T` asks for.
        let items: IShellItemArray = unsafe { self.folder.Items(SVGIO_SELECTION) }?;
        // SAFETY: takes no pointer.
        let count = unsafe { items.GetCount() }?;
        (0..count)
            .map(|index| {
                // SAFETY: takes no pointer; an item that is gone makes the call fail.
                let item = unsafe { items.GetItemAt(index) }?;
                // SAFETY: the item is live and the caller owns the returned list.
                let list = unsafe { SHGetIDListFromObject(&item) }?;
                // SAFETY: see above.
                Ok(unsafe { ItemId::from_shell(list) })
            })
            .collect()
    }

    /// The folder itself.
    pub(super) fn location(&self) -> Result<ItemId> {
        // SAFETY: the view returns the interface that `T` asks for.
        let folder: IPersistFolder2 = unsafe { self.folder.GetFolder() }?;
        // SAFETY: the caller owns the returned list.
        let list = unsafe { folder.GetCurFolder() }?;
        // SAFETY: see above.
        Ok(unsafe { ItemId::from_shell(list) })
    }

    pub(super) fn run(&self, command: ViewCommand) -> Result<()> {
        match command {
            // SAFETY: takes no argument.
            ViewCommand::Refresh => unsafe { self.shell.Refresh() }?,
            ViewCommand::Show(layout) => {
                let (mode, size) = layout.mode();
                // SAFETY: takes no pointer.
                unsafe { self.folder.SetViewModeAndIconSize(mode, size) }?;
            }
            ViewCommand::Sort(key) => self.sort(key)?,
            ViewCommand::Rename => {
                // SAFETY: takes no argument.
                let focused = unsafe { self.folder.GetFocusedItem() }?;
                // SAFETY: takes no pointer.
                unsafe { self.folder.SelectItem(focused, SVSI_EDIT.0.cast_unsigned()) }?;
            }
        }
        Ok(())
    }

    fn sort(&self, key: SortKey) -> Result<()> {
        let mut current = [SORTCOLUMN::default()];
        // SAFETY: the array outlives the call, which receives its length.
        let is_known = unsafe { self.folder.GetSortColumns(&mut current) }.is_ok();
        let ascending = SORTCOLUMN {
            propkey: key.property(),
            direction: SORT_ASCENDING,
        };
        let wanted = if is_known && current == [ascending] {
            SORTCOLUMN {
                direction: SORT_DESCENDING,
                ..ascending
            }
        } else {
            ascending
        };
        // SAFETY: the array outlives the call, which receives its length.
        Ok(unsafe { self.folder.SetSortColumns(&[wanted]) }?)
    }
}

/// The view of the desktop, then the one of each tab.
fn all_views(windows: &IShellWindows) -> Result<impl Iterator<Item = IShellView>> {
    // SAFETY: takes no argument.
    let count = unsafe { windows.Count() }?;
    let tabs = (0..count).filter_map(|index| {
        // SAFETY: the index is a valid value; a closed window makes the call fail.
        unsafe { windows.Item(&VARIANT::from(index)) }.ok()
    });
    Ok(desktop(windows)
        .into_iter()
        .chain(tabs)
        .filter_map(|window| view_of(&window)))
}

fn desktop(windows: &IShellWindows) -> Option<IDispatch> {
    let place = VARIANT::from(CSIDL_DESKTOP.cast_signed());
    let nothing = VARIANT::default();
    let mut handle = 0_i32;
    // SAFETY: both values and `handle` outlive the call.
    unsafe {
        windows.FindWindowSW(
            &raw const place,
            &raw const nothing,
            SWC_DESKTOP,
            &raw mut handle,
            SWFO_NEEDDISPATCH,
        )
    }
    .ok()
}

fn view_of(window: &IDispatch) -> Option<IShellView> {
    let services: IServiceProvider = window.cast().ok()?;
    // SAFETY: the identifier is static and the service returns the interface asked for.
    let browser: IShellBrowser = unsafe { services.QueryService(&SID_STopLevelBrowser) }.ok()?;
    // SAFETY: takes no argument.
    unsafe { browser.QueryActiveShellView() }.ok()
}
