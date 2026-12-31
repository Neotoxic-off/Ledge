//! The virtual desktops of Windows: read from the registry, where Explorer keeps them, and changed
//! with the shortcuts of Windows.

use std::{
    os::windows::io::OwnedHandle,
    sync::Arc,
    thread::{self, JoinHandle},
};

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, WAIT_FAILED, WAIT_OBJECT_0},
        System::{
            Registry::{
                HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET,
                REG_NOTIFY_CHANGE_NAME, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegNotifyChangeKeyValue,
                RegOpenKeyExW,
            },
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{INFINITE, SetEvent, WaitForMultipleObjects},
        },
        UI::Input::KeyboardAndMouse::{
            VIRTUAL_KEY, VK_D, VK_F4, VK_LCONTROL, VK_LEFT, VK_LWIN, VK_RIGHT, VK_TAB,
        },
    },
    core::{GUID, HSTRING, Owned, PCWSTR},
};

use crate::{
    Result,
    desktop::press_shortcut,
    interop::{EventReset, event, last_error, raw},
    registry,
};

const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
const ID_SIZE: usize = 16;
/// Windows writes no list before the user makes a second desktop.
const ONLY_DESKTOP: DesktopId = DesktopId(GUID::zeroed());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesktopId(GUID);

impl DesktopId {
    /// From the bytes that Windows keeps: the first three parts are written backwards.
    #[must_use]
    pub fn from_bytes(bytes: [u8; ID_SIZE]) -> Self {
        let mut ordered = bytes;
        for part in [0..4, 4..6, 6..8] {
            ordered[part].reverse();
        }
        Self(GUID::from_u128(u128::from_be_bytes(ordered)))
    }

    pub(crate) const fn guid(self) -> GUID {
        self.0
    }

    /// The key that holds the name of the desktop.
    fn key(self) -> String {
        format!(r"{EXPLORER}\VirtualDesktops\Desktops\{{{:?}}}", self.0)
    }
}

impl From<GUID> for DesktopId {
    fn from(id: GUID) -> Self {
        Self(id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualDesktop {
    pub id: DesktopId,
    /// `None` until the user names it.
    pub name: Option<String>,
}

/// At least one desktop, from left to right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualDesktops {
    pub all: Vec<VirtualDesktop>,
    /// The position of the one on the screen, or `None` when Windows does not say.
    pub current: Option<usize>,
}

impl VirtualDesktops {
    /// How many desktops to the right `target` is; negative to the left.
    fn steps_to(&self, target: DesktopId) -> Option<i32> {
        let to = self.all.iter().position(|desktop| desktop.id == target)?;
        Some(i32::try_from(to).ok()? - i32::try_from(self.current?).ok()?)
    }
}

/// # Errors
/// Fails when Windows refuses to read the registry.
pub fn read() -> Result<VirtualDesktops> {
    let shared = HSTRING::from(shared_key());
    let session = HSTRING::from(session_key()?);
    let binary = |key: &HSTRING, name: &str| {
        registry::read(
            PCWSTR(key.as_ptr()),
            &HSTRING::from(name),
            RRF_RT_REG_BINARY,
        )
    };
    let ids = parse_ids(&binary(&shared, "VirtualDesktopIDs")?.unwrap_or_default());
    // Some versions of Windows keep the current one apart for each session.
    let candidates = [
        binary(&shared, "CurrentVirtualDesktop")?,
        binary(&session, "CurrentVirtualDesktop")?,
    ];
    let current = position_of_current(&ids, &candidates);
    let all = ids
        .into_iter()
        .map(|id| {
            Ok(VirtualDesktop {
                id,
                name: name(id)?,
            })
        })
        .collect::<Result<_>>()?;
    Ok(VirtualDesktops { all, current })
}

fn name(id: DesktopId) -> Result<Option<String>> {
    let key = HSTRING::from(id.key());
    let bytes = registry::read(PCWSTR(key.as_ptr()), &HSTRING::from("Name"), RRF_RT_REG_SZ)?;
    let name = bytes.map(|bytes| registry::text(&bytes));
    Ok(name.filter(|name| !name.is_empty()))
}

/// Bytes after the last whole identifier are ignored.
fn parse_ids(bytes: &[u8]) -> Vec<DesktopId> {
    let (whole, _) = bytes.as_chunks::<ID_SIZE>();
    if whole.is_empty() {
        return vec![ONLY_DESKTOP];
    }
    whole.iter().copied().map(DesktopId::from_bytes).collect()
}

/// The first candidate that names a desktop of the list. A single desktop is always the current one.
fn position_of_current(ids: &[DesktopId], candidates: &[Option<Vec<u8>>]) -> Option<usize> {
    if ids.len() == 1 {
        return Some(0);
    }
    candidates.iter().flatten().find_map(|bytes| {
        let current = DesktopId::from_bytes(bytes.as_slice().try_into().ok()?);
        ids.iter().position(|id| *id == current)
    })
}

fn shared_key() -> String {
    format!(r"{EXPLORER}\VirtualDesktops")
}

fn session_key() -> Result<String> {
    let mut session = 0;
    // SAFETY: `session` outlives the call, which only writes to it.
    unsafe { ProcessIdToSessionId(std::process::id(), &raw mut session) }?;
    Ok(format!(r"{EXPLORER}\SessionInfo\{session}\VirtualDesktops"))
}

/// Goes to a desktop, one step at a time as the user would. Does nothing when the desktop is gone or
/// when Windows does not say which one is current.
///
/// # Errors
/// Fails when an elevated window has the keyboard.
pub fn go_to(target: DesktopId) -> Result<()> {
    match read()?.steps_to(target) {
        None | Some(0) => Ok(()),
        Some(steps) => step(steps),
    }
}

/// The desktop with this number, from the left. `None` when there are fewer.
///
/// # Errors
/// Fails when the registry cannot be read.
pub fn numbered(number: u8) -> Result<Option<DesktopId>> {
    let index = usize::from(number).checked_sub(1);
    let desktops = read()?;
    Ok(index
        .and_then(|index| desktops.all.get(index))
        .map(|desktop| desktop.id))
}

/// Goes this many desktops to the right, or to the left when negative. Windows stops at the ends.
///
/// # Errors
/// Fails when an elevated window has the keyboard.
pub fn step(steps: i32) -> Result<()> {
    press_shortcut(&[VK_LWIN, VK_LCONTROL], &arrows(steps))
}

fn arrows(steps: i32) -> Vec<VIRTUAL_KEY> {
    let arrow = if steps < 0 { VK_LEFT } else { VK_RIGHT };
    (0..steps.unsigned_abs()).map(|_| arrow).collect()
}

/// Makes a new desktop after the last one, and goes there.
///
/// # Errors
/// Fails when an elevated window has the keyboard.
pub fn add() -> Result<()> {
    press_shortcut(&[VK_LWIN, VK_LCONTROL], &[VK_D])
}

/// Closes the desktop in use. Its windows go to the one before it.
///
/// # Errors
/// Fails when an elevated window has the keyboard.
pub fn close_current() -> Result<()> {
    press_shortcut(&[VK_LWIN, VK_LCONTROL], &[VK_F4])
}

/// Shows every window and every desktop.
///
/// # Errors
/// Fails when an elevated window has the keyboard.
pub fn open_task_view() -> Result<()> {
    press_shortcut(&[VK_LWIN], &[VK_TAB])
}

/// Reports until it is dropped.
#[must_use = "the desktops are no longer reported once this is dropped"]
pub struct DesktopWatcher {
    stop: Arc<OwnedHandle>,
    thread: Option<JoinHandle<()>>,
}

/// Calls `report` from a thread of its own with the desktops, now and after each change. The thread
/// sleeps in between.
///
/// # Errors
/// Fails when Windows has no thread or event to give.
pub fn watch(report: impl FnMut(VirtualDesktops) + Send + 'static) -> Result<DesktopWatcher> {
    let stop = Arc::new(event(EventReset::Manual)?);
    let stopped = Arc::clone(&stop);
    let thread = thread::Builder::new()
        .name("ledge desktops".to_owned())
        .spawn(move || {
            if let Err(error) = follow(&stopped, report) {
                eprintln!("ledge: the desktops are no longer followed: {error}");
            }
        })?;
    Ok(DesktopWatcher {
        stop,
        thread: Some(thread),
    })
}

impl Drop for DesktopWatcher {
    fn drop(&mut self) {
        // SAFETY: the event is live.
        if let Err(error) = unsafe { SetEvent(raw(&*self.stop)) } {
            eprintln!("ledge: cannot stop following the desktops: {error}");
            return;
        }
        if let Some(Err(_)) = self.thread.take().map(JoinHandle::join) {
            eprintln!("ledge: the thread of the desktops had stopped on an error");
        }
    }
}

fn follow(stop: &OwnedHandle, mut report: impl FnMut(VirtualDesktops)) -> Result<()> {
    let keys = [shared_key(), session_key()?];
    let mut known = None;
    loop {
        // Before the read, so that no change is lost in between.
        let alerts = [Alert::set(&keys[0])?, Alert::set(&keys[1])?];
        match read() {
            Ok(latest) if known.as_ref() != Some(&latest) => {
                report(latest.clone());
                known = Some(latest);
            }
            Ok(_) => {}
            Err(error) => eprintln!("ledge: cannot read the desktops: {error}"),
        }
        let ends = [raw(stop), raw(&alerts[0].changed), raw(&alerts[1].changed)];
        // SAFETY: every handle is live during the call.
        let end = unsafe { WaitForMultipleObjects(&ends, false, INFINITE) };
        if end == WAIT_FAILED {
            return Err(last_error());
        }
        if end == WAIT_OBJECT_0 {
            return Ok(());
        }
    }
}

/// Tells once that something changed under a key. Closing a key sets its event, so each alert has an
/// event of its own.
struct Alert {
    changed: OwnedHandle,
    _key: Owned<HKEY>,
}

impl Alert {
    /// While the key does not exist, tells when a key appears next to where it will be.
    fn set(path: &str) -> Result<Self> {
        let (key, is_whole) = open_nearest(path)?;
        let filter = if is_whole {
            REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET
        } else {
            REG_NOTIFY_CHANGE_NAME
        };
        let changed = event(EventReset::Manual)?;
        // SAFETY: the key and the event are live; both are kept until the alert is dropped.
        unsafe { RegNotifyChangeKeyValue(*key, is_whole, filter, Some(raw(&changed)), true) }
            .ok()?;
        Ok(Self { changed, _key: key })
    }
}

/// Opens a key, or the closest one above it that exists. Tells whether it is the key itself.
fn open_nearest(path: &str) -> Result<(Owned<HKEY>, bool)> {
    let mut nearest = path;
    loop {
        let mut opened = HKEY::default();
        let name = HSTRING::from(nearest);
        // SAFETY: the name is null-terminated and `opened` outlives the call.
        let status =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &name, None, KEY_NOTIFY, &raw mut opened) };
        match nearest.rsplit_once('\\') {
            Some((parent, _)) if status == ERROR_FILE_NOT_FOUND => nearest = parent,
            _ => {
                status.ok()?;
                // SAFETY: the key was just opened and nothing else closes it.
                return Ok((unsafe { Owned::new(opened) }, nearest == path));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use super::*;

    const FIRST: [u8; ID_SIZE] = [
        0x17, 0xD2, 0x87, 0x0A, 0x7A, 0x6B, 0x11, 0x40, 0x93, 0x89, 0x99, 0xE0, 0x52, 0xCA, 0xEF,
        0xD7,
    ];
    const SECOND: [u8; ID_SIZE] = [2; ID_SIZE];
    const THIRD: [u8; ID_SIZE] = [3; ID_SIZE];

    fn three() -> Vec<DesktopId> {
        parse_ids(&[FIRST, SECOND, THIRD].concat())
    }

    #[test]
    fn a_missing_or_broken_list_is_one_desktop() {
        assert_eq!(parse_ids(&[]), [ONLY_DESKTOP]);
        assert_eq!(parse_ids(&FIRST[..15]), [ONLY_DESKTOP]);
        assert_eq!(position_of_current(&[ONLY_DESKTOP], &[None]), Some(0));
    }

    #[test]
    fn bytes_after_the_last_identifier_are_ignored() {
        let bytes = [&FIRST[..], &SECOND[..], &THIRD[..7]].concat();
        let expected = [FIRST, SECOND].map(DesktopId::from_bytes);
        assert_eq!(parse_ids(&bytes), expected);
    }

    #[test]
    fn the_current_desktop_is_the_first_one_that_is_known() {
        let current = |candidates: &[Option<Vec<u8>>]| position_of_current(&three(), candidates);
        let known = Some(THIRD.to_vec());
        assert_eq!(current(&[known.clone(), Some(FIRST.to_vec())]), Some(2));
        assert_eq!(current(&[None, known.clone()]), Some(2));
        assert_eq!(current(&[Some(vec![9; ID_SIZE]), known]), Some(2));
        assert_eq!(current(&[Some(vec![9; ID_SIZE]), None]), None);
        assert_eq!(current(&[Some(FIRST[..3].to_vec()), Some(vec![])]), None);
    }

    #[test]
    fn the_key_of_a_name_is_written_as_windows_does() {
        let key = DesktopId::from_bytes(FIRST).key();
        assert!(
            key.ends_with(r"\Desktops\{0A87D217-6B7A-4011-9389-99E052CAEFD7}"),
            "{key}"
        );
    }

    #[test]
    fn a_jump_takes_one_step_for_each_desktop_on_the_way() {
        let ids = three();
        let steps = |current, target: [u8; ID_SIZE]| {
            let all = ids.iter().map(|&id| VirtualDesktop { id, name: None });
            let desktops = VirtualDesktops {
                all: all.collect(),
                current,
            };
            desktops.steps_to(DesktopId::from_bytes(target))
        };
        assert_eq!(steps(Some(0), THIRD), Some(2));
        assert_eq!(steps(Some(2), FIRST), Some(-2));
        assert_eq!(steps(Some(1), SECOND), Some(0));
        assert_eq!(steps(None, SECOND), None);
        assert_eq!(steps(Some(0), [9; ID_SIZE]), None);
        assert_eq!(arrows(2), [VK_RIGHT, VK_RIGHT]);
        assert_eq!(arrows(-1), [VK_LEFT]);
        assert_eq!(arrows(0), []);
    }

    #[test]
    fn a_key_that_does_not_exist_is_awaited_from_the_one_above() -> Result<()> {
        let (_, is_whole) = open_nearest(r"Software\Ledge no such key\Neither this")?;
        assert!(!is_whole);
        let (_, is_there) = open_nearest("Software")?;
        assert!(is_there);
        Ok(())
    }

    #[test]
    fn the_desktops_are_reported_at_once_and_the_thread_stops() -> Result<()> {
        let (sender, reports) = mpsc::channel();
        let watcher = watch(move |desktops| {
            let _receiver_left = sender.send(desktops);
        })?;
        let first = reports.recv_timeout(Duration::from_secs(5));
        assert!(first.is_ok_and(|desktops| !desktops.all.is_empty()));
        drop(watcher);
        // Without a change nothing more is reported, and the sender is gone with the thread.
        assert_eq!(reports.try_iter().count(), 0);
        Ok(())
    }
}
