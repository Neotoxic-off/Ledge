//! Loads the menu hook into Explorer, and nowhere else.

use std::{
    collections::{HashMap, HashSet},
    env,
    path::PathBuf,
    ptr,
};

use windows::{
    Win32::{
        Foundation::{FARPROC, HMODULE, HWND, LPARAM, WPARAM},
        System::{
            LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW},
            SystemInformation::GetWindowsDirectoryW,
        },
        UI::WindowsAndMessaging::{
            EnumChildWindows, EnumWindows, GetClassNameW, GetWindowThreadProcessId, HHOOK,
            HOOKPROC, PostThreadMessageW, SetWindowsHookExW, WH_GETMESSAGE, WM_NULL,
        },
    },
    core::{BOOL, HSTRING, Owned},
};

use ledge_hook::protocol::HOOK_PROCEDURE;

use crate::{
    Error, Result,
    process::{Elevation, Process, ProcessId},
    taskbar::explorer_process,
    windows_list::WindowId,
};

#[cfg(not(feature = "embedded-hook"))]
const DLL_NAME: &str = "ledge_hook.dll";
const PROGRAM: &str = "explorer.exe";
const VIEW_CLASS: &str = "SHELLDLL_DefView";
/// Folder windows, and the two windows that can hold the icons of the desktop.
const HOST_CLASSES: [&str; 3] = ["CabinetWClass", "Progman", "WorkerW"];
const CLASS_NAME_CAPACITY: usize = 64;
const PATH_CAPACITY: usize = 260;

/// The process that owns the desktop, or `None` while Explorer is not running.
#[must_use]
pub fn shell_process() -> Option<ProcessId> {
    explorer_process().map(ProcessId)
}

/// Whether a window can show a folder. It looks at its class only.
#[must_use]
pub fn is_folder_window(window: WindowId) -> bool {
    HOST_CLASSES.contains(&class_name(window.handle()).as_str())
}

/// The hook on each thread of Explorer that shows a folder. Windows removes it when Ledge ends,
/// however it ends.
pub struct FolderHook {
    // Declared first: the hooks go away before the module that holds their procedure.
    hooks: HashMap<ThreadId, Owned<HHOOK>>,
    procedure: HOOKPROC,
    module: Owned<HMODULE>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ThreadId(u32);

impl FolderHook {
    /// Loads the DLL that lies next to this program. No thread is hooked yet.
    ///
    /// # Errors
    /// Fails when the DLL is missing or is not the one of Ledge.
    pub fn load() -> Result<Self> {
        let path = dll_path()?;
        // SAFETY: the path is absolute, so Windows searches no other folder, and the DLL runs no
        // code of its own when it loads.
        let module = unsafe {
            LoadLibraryExW(
                &HSTRING::from(path.as_path()),
                None,
                LOAD_WITH_ALTERED_SEARCH_PATH,
            )
        }?;
        // SAFETY: the module was just loaded and nothing else owns it.
        let module = unsafe { Owned::new(module) };
        // SAFETY: the name is a static null-terminated string.
        let address = unsafe { GetProcAddress(*module, HOOK_PROCEDURE) };
        if address.is_none() {
            return Err(Error::HookMissing(path));
        }
        // SAFETY: both are optional function pointers, and the DLL exports this name with the
        // signature of a hook procedure.
        let procedure = unsafe { std::mem::transmute::<FARPROC, HOOKPROC>(address) };
        Ok(Self {
            hooks: HashMap::new(),
            procedure,
            module,
        })
    }

    /// Hooks the threads that show a folder and have no hook yet, and forgets the finished ones.
    ///
    /// # Errors
    /// Fails when Windows refuses a hook.
    pub fn follow_folders(&mut self) -> Result<()> {
        let wanted = folder_threads()?;
        self.hooks.retain(|thread, _| wanted.contains(thread));
        for thread in wanted {
            if !self.hooks.contains_key(&thread) {
                self.hooks.insert(thread, self.install(thread)?);
            }
        }
        Ok(())
    }

    fn install(&self, thread: ThreadId) -> Result<Owned<HHOOK>> {
        let module = Some((*self.module).into());
        // SAFETY: the procedure belongs to `module`, which outlives the hook, and `folder_threads`
        // only returns threads of Explorer.
        let hook = unsafe { SetWindowsHookExW(WH_GETMESSAGE, self.procedure, module, thread.0) }?;
        // SAFETY: the hook was just installed and nothing else owns it.
        Ok(unsafe { Owned::new(hook) })
    }
}

impl Drop for FolderHook {
    fn drop(&mut self) {
        let threads: Vec<ThreadId> = self.hooks.keys().copied().collect();
        self.hooks.clear();
        for thread in threads {
            // Explorer frees the DLL when its threads next look at their messages.
            // SAFETY: WM_NULL carries nothing; a finished thread makes the call fail.
            let _posted = unsafe { PostThreadMessageW(thread.0, WM_NULL, WPARAM(0), LPARAM(0)) };
        }
    }
}

/// The DLL that this program carries, so that both always change together.
#[cfg(feature = "embedded-hook")]
static DLL: &[u8] = include_bytes!(env!("LEDGE_HOOK_DLL"));

/// Writes the DLL next to the program. Its name holds the version: Explorer may still use the
/// file of the previous one.
// shortcut: the files of old versions stay there, extend with a cleaning when they add up.
#[cfg(feature = "embedded-hook")]
fn dll_path() -> Result<PathBuf> {
    let name = concat!("ledge_hook-", env!("CARGO_PKG_VERSION"), ".dll");
    let path = env::current_exe()?.with_file_name(name);
    let is_there = std::fs::read(&path).is_ok_and(|bytes| bytes == DLL);
    if !is_there {
        std::fs::write(&path, DLL)?;
    }
    Ok(path)
}

#[cfg(not(feature = "embedded-hook"))]
fn dll_path() -> Result<PathBuf> {
    env::current_exe()
        .ok()
        .map(|program| program.with_file_name(DLL_NAME))
        .filter(|path| path.is_absolute())
        .ok_or_else(|| Error::HookMissing(DLL_NAME.into()))
}

fn folder_threads() -> Result<HashSet<ThreadId>> {
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: `collect` receives `windows`, which outlives this synchronous call.
    unsafe { EnumWindows(Some(collect), destination(&mut windows)) }?;
    let mut known: HashMap<u32, bool> = HashMap::new();
    let mut threads = HashSet::new();
    for window in windows {
        if !HOST_CLASSES.contains(&class_name(window).as_str()) {
            continue;
        }
        let (process, _) = owner_of(window);
        if *known
            .entry(process)
            .or_insert_with(|| is_explorer(ProcessId(process)))
        {
            threads.extend(view_threads(window));
        }
    }
    Ok(threads)
}

/// The threads of the folder views inside a window: one per tab at most.
fn view_threads(window: HWND) -> Vec<ThreadId> {
    let mut children: Vec<HWND> = Vec::new();
    // SAFETY: `collect` receives `children`, which outlives this synchronous call. The returned
    // value has no meaning.
    let _unused =
        unsafe { EnumChildWindows(Some(window), Some(collect), destination(&mut children)) };
    children
        .into_iter()
        .filter(|&child| class_name(child) == VIEW_CLASS)
        .map(|view| owner_of(view).1)
        .collect()
}

/// True for the Explorer of Windows itself, running with the rights of the user.
pub(super) fn is_explorer(process: ProcessId) -> bool {
    let Ok(process) = Process::open(process) else {
        return false;
    };
    let is_genuine = process
        .path()
        .zip(windows_folder())
        .is_some_and(|(path, folder)| {
            path.as_os_str()
                .eq_ignore_ascii_case(folder.join(PROGRAM).as_os_str())
        });
    is_genuine && matches!(process.elevation(), Ok(Elevation::Standard))
}

fn windows_folder() -> Option<PathBuf> {
    let mut buffer = [0_u16; PATH_CAPACITY];
    // SAFETY: the buffer outlives the call, which receives its length.
    let length = unsafe { GetWindowsDirectoryW(Some(&mut buffer)) };
    let name = buffer.get(..usize::try_from(length).ok()?)?;
    (!name.is_empty()).then(|| PathBuf::from(String::from_utf16_lossy(name)))
}

/// The process and the thread of a window. Both are zero when it is gone.
pub(super) fn owner_of(window: HWND) -> (u32, ThreadId) {
    let mut process = 0_u32;
    // SAFETY: `process` outlives the call; a stale window leaves it at zero.
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
    (process, ThreadId(thread))
}

pub(super) fn is_folder_view(window: HWND) -> bool {
    class_name(window) == VIEW_CLASS
}

fn class_name(window: HWND) -> String {
    let mut buffer = [0_u16; CLASS_NAME_CAPACITY];
    // SAFETY: the buffer outlives the call, which receives its length.
    let length = unsafe { GetClassNameW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..usize::try_from(length).unwrap_or(0)])
}

fn destination(windows: &mut Vec<HWND>) -> LPARAM {
    LPARAM(ptr::from_mut(windows).expose_provenance().cast_signed())
}

extern "system" fn collect(window: HWND, destination: LPARAM) -> BOOL {
    let windows = ptr::with_exposed_provenance_mut::<Vec<HWND>>(destination.0.cast_unsigned());
    // SAFETY: the caller passed a pointer to its own vector, which nothing else uses meanwhile.
    unsafe { &mut *windows }.push(window);
    true.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_program_is_not_taken_for_explorer() {
        assert!(!is_explorer(ProcessId(std::process::id())));
        assert!(!is_explorer(ProcessId(0)));
    }
}
