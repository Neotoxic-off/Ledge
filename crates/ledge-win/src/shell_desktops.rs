//! Sends windows of other programs to another virtual desktop, or shows them on all of them.
//!
//! Windows only documents this for the windows of the program that asks. These are the interfaces
//! that Explorer uses itself, declared here by hand. They change with Windows, their identifiers
//! too: they are asked for at each use, and compared with the registry before anything changes.

use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::IServiceProvider,
        UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager},
    },
    core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface},
};

use crate::{
    Error, Result,
    interop::create_object,
    virtual_desktops::{self, DesktopId},
    windows_list::WindowId,
};

const IMMERSIVE_SHELL: GUID = GUID::from_u128(0xc2f03a33_21f5_47fa_b4bb_156362a2f239);
const DESKTOP_MANAGER: GUID = GUID::from_u128(0xc5e0cdca_7b6e_41b2_9fc4_d93975cc467b);
const PINNED_VIEWS: GUID = GUID::from_u128(0xb5a399e7_1c87_46b8_88e9_fc5747b171bd);

/// The methods declared before `FindDesktop`, after `GetCurrentDesktop`.
const BEFORE_FIND: usize = 7;
/// The methods declared before `GetViewForHwnd`.
const BEFORE_VIEW: usize = 3;
/// The methods declared before `PinView`.
const BEFORE_PIN: usize = 4;

/// Receives an interface.
type Out = *mut *mut c_void;
type GetOne = unsafe extern "system" fn(*mut c_void, Out) -> HRESULT;
type ActOnView = unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT;

#[repr(C)]
struct ManagerVtbl {
    base: IUnknown_Vtbl,
    get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    move_view: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT,
    unused_can_move: usize,
    get_current: GetOne,
    unused: [usize; BEFORE_FIND],
    find: unsafe extern "system" fn(*mut c_void, *const GUID, Out) -> HRESULT,
}

#[repr(C)]
struct DesktopVtbl {
    base: IUnknown_Vtbl,
    unused_is_visible: usize,
    get_id: unsafe extern "system" fn(*mut c_void, *mut GUID) -> HRESULT,
}

#[repr(C)]
struct ViewsVtbl {
    base: IUnknown_Vtbl,
    unused: [usize; BEFORE_VIEW],
    of_window: unsafe extern "system" fn(*mut c_void, HWND, Out) -> HRESULT,
}

#[repr(C)]
struct PinsVtbl {
    base: IUnknown_Vtbl,
    unused: [usize; BEFORE_PIN],
    pin: ActOnView,
    unpin: ActOnView,
}

#[repr(transparent)]
#[derive(Clone)]
struct Manager(IUnknown);

#[repr(transparent)]
#[derive(Clone)]
struct Desktop(IUnknown);

#[repr(transparent)]
#[derive(Clone)]
struct Views(IUnknown);

#[repr(transparent)]
#[derive(Clone)]
struct Pins(IUnknown);

// SAFETY: a transparent wrapper of `IUnknown`, with the identifier and the method order of the
// interface.
unsafe impl Interface for Manager {
    type Vtable = ManagerVtbl;
    const IID: GUID = GUID::from_u128(0x53f5ca0b_158f_4124_900c_057158060b27);
}

// SAFETY: as above.
unsafe impl Interface for Desktop {
    type Vtable = DesktopVtbl;
    const IID: GUID = GUID::from_u128(0x3f07f4be_b107_441a_af0f_39d82529072c);
}

// SAFETY: as above.
unsafe impl Interface for Views {
    type Vtable = ViewsVtbl;
    const IID: GUID = GUID::from_u128(0x1841c6d7_4f9d_42c0_af41_8747538f10e5);
}

// SAFETY: as above.
unsafe impl Interface for Pins {
    type Vtable = PinsVtbl;
    const IID: GUID = GUID::from_u128(0x4ce81583_1e4c_4632_a621_07a53543148f);
}

/// Sends a window to a desktop, without going there.
///
/// # Errors
/// Fails when the window or the desktop is gone, and on a version of Windows that does this in
/// another way.
pub fn send(window: WindowId, desktop: DesktopId) -> Result<()> {
    let shell = connect()?;
    let manager = checked_manager(&shell)?;
    let view = view_of(&shell, window)?;
    let id = desktop.guid();
    let find = manager.vtable().find;
    // SAFETY: the interface is live and the identifier outlives the call.
    let target: Desktop = received(|out| unsafe { find(manager.as_raw(), &raw const id, out) })?;
    let move_view = manager.vtable().move_view;
    // SAFETY: the three interfaces are live during the call.
    unsafe { move_view(manager.as_raw(), view.as_raw(), target.as_raw()) }.ok()?;
    if desktop_of(window)? == desktop {
        Ok(())
    } else {
        Err(Error::DesktopsUnsupported)
    }
}

/// The desktop that a window is on, as Windows documents it.
///
/// # Errors
/// Fails when the window is gone or belongs to no desktop.
pub fn desktop_of(window: WindowId) -> Result<DesktopId> {
    let manager: IVirtualDesktopManager = create_object(&VirtualDesktopManager)?;
    // SAFETY: a stale window makes the call fail.
    let id = unsafe { manager.GetWindowDesktopId(window.handle()) }?;
    Ok(DesktopId::from(id))
}

/// Shows a window on every desktop.
///
/// # Errors
/// Fails when the window is gone, and on a version of Windows that does this in another way.
pub fn show_everywhere(window: WindowId) -> Result<()> {
    act_on_view(window, |pins| pins.vtable().pin)
}

/// Shows a window on the current desktop only.
///
/// # Errors
/// Fails like [`show_everywhere`].
pub fn show_on_one(window: WindowId) -> Result<()> {
    act_on_view(window, |pins| pins.vtable().unpin)
}

fn act_on_view(window: WindowId, method: impl FnOnce(&Pins) -> ActOnView) -> Result<()> {
    let shell = connect()?;
    checked_manager(&shell)?;
    let pins: Pins = service(&shell, &PINNED_VIEWS)?;
    let view = view_of(&shell, window)?;
    // SAFETY: both interfaces are live during the call.
    unsafe { method(&pins)(pins.as_raw(), view.as_raw()) }.ok()?;
    Ok(())
}

fn connect() -> Result<IServiceProvider> {
    create_object(&IMMERSIVE_SHELL)
}

fn service<T: Interface>(shell: &IServiceProvider, name: &GUID) -> Result<T> {
    // SAFETY: the name outlives the call, and `T` checks the interface it receives.
    unsafe { shell.QueryService(name) }.map_err(|_| Error::DesktopsUnsupported)
}

/// The manager, once it says the same as the registry about the desktops.
fn checked_manager(shell: &IServiceProvider) -> Result<Manager> {
    let manager: Manager = service(shell, &DESKTOP_MANAGER)?;
    let known = virtual_desktops::read()?;
    let mut count = 0;
    let get_count = manager.vtable().get_count;
    // SAFETY: the interface is live and `count` outlives the call.
    unsafe { get_count(manager.as_raw(), &raw mut count) }.ok()?;
    if usize::try_from(count) != Ok(known.all.len()) {
        return Err(Error::DesktopsUnsupported);
    }
    // A single desktop may have no identifier in the registry.
    let expected = known.current.filter(|_| count > 1);
    let expected = expected.and_then(|index| known.all.get(index));
    if expected.is_some_and(|desktop| current(&manager).ok() != Some(desktop.id)) {
        return Err(Error::DesktopsUnsupported);
    }
    Ok(manager)
}

fn current(manager: &Manager) -> Result<DesktopId> {
    let get_current = manager.vtable().get_current;
    // SAFETY: the interface is live.
    let desktop: Desktop = received(|out| unsafe { get_current(manager.as_raw(), out) })?;
    let mut id = GUID::zeroed();
    let get_id = desktop.vtable().get_id;
    // SAFETY: the interface is live and `id` outlives the call.
    unsafe { get_id(desktop.as_raw(), &raw mut id) }.ok()?;
    Ok(DesktopId::from(id))
}

/// What Explorer keeps about a window.
fn view_of(shell: &IServiceProvider, window: WindowId) -> Result<IUnknown> {
    let views: Views = service(shell, &Views::IID)?;
    let of_window = views.vtable().of_window;
    // SAFETY: the interface is live; a stale window makes the call fail.
    received(|out| unsafe { of_window(views.as_raw(), window.handle(), out) })
}

/// Calls a method that gives an interface, and checks its type.
fn received<T: Interface>(method: impl FnOnce(Out) -> HRESULT) -> Result<T> {
    let mut given: *mut c_void = std::ptr::null_mut();
    method(&raw mut given).ok()?;
    if given.is_null() {
        return Err(Error::DesktopsUnsupported);
    }
    // SAFETY: the method gave a live interface, whose reference now belongs to this value.
    let unknown = unsafe { IUnknown::from_raw(given) };
    Ok(unknown.cast()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only reads: tells whether this version of Windows is known.
    #[test]
    fn the_shell_agrees_with_the_registry_or_is_refused() -> Result<()> {
        match checked_manager(&connect()?) {
            Ok(_) => println!("this version of Windows is known"),
            Err(error) => assert!(matches!(
                error,
                Error::DesktopsUnsupported | Error::Windows(_)
            )),
        }
        Ok(())
    }

    /// Moving or pinning a window would show on the desktops of the user: only a real run proves it.
    #[test]
    fn a_window_that_does_not_exist_is_refused() {
        let nobody = WindowId::from_number(0);
        assert!(show_everywhere(nobody).is_err());
        assert!(show_on_one(nobody).is_err());
        assert!(send(nobody, DesktopId::from(GUID::zeroed())).is_err());
    }
}
