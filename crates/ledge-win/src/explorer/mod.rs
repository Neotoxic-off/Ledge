//! The right-click menu of Explorer's folder views, shown by Ledge instead.
//!
//! [`FolderHook`] loads `ledge_hook.dll` into the threads of Explorer that show a folder, and
//! [`MenuHost`] receives their requests. [`MenuSession`] then reads the menu of Windows from this
//! process: nothing else runs inside Explorer.

mod folder;
mod hook;
mod host;
mod item_id;
mod menu;
mod pump;
mod session;

pub use folder::{Layout, SortKey, ViewCommand};
pub use hook::{FolderHook, is_folder_window, shell_process};
pub use host::{FolderMenuRequest, MenuHost, show_original};
pub use ledge_hook::protocol::MenuTrigger;
pub use menu::{CommandId, EntryState, MenuEntry, MenuItem, Outcome, SubmenuId};
pub use pump::{pump_messages, pump_until_windows_close};
pub use session::{Choice, MenuSession, Target, can_paste, view_corner};
