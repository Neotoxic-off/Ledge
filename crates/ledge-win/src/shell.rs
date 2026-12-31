//! The hidden window that keeps the taskbar hidden and runs the message loop.

use std::{
    cell::RefCell,
    collections::VecDeque,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, Threading::SetProcessShutdownParameters},
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
                EVENT_OBJECT_SHOW, FindWindowW, GetMessageW, MSG, OBJID_WINDOW, PM_REMOVE,
                PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassW,
                RegisterWindowMessageW, SetTimer, TranslateMessage, WINDOW_EX_STYLE,
                WINEVENT_OUTOFCONTEXT, WM_APP, WM_CLOSE, WM_DESTROY, WM_ENDSESSION,
                WM_QUERYENDSESSION, WM_QUIT, WM_TIMER, WNDCLASSW, WS_POPUP,
            },
        },
    },
    core::{PCWSTR, w},
};

use crate::{
    Error, Result, banners,
    surface::{self, Input, SurfaceId},
    taskbar, tray,
};

const WINDOW_CLASS: PCWSTR = w!("Ledge.Shell");
const HEARTBEAT_TIMER: usize = 1;
const WM_WAKE: u32 = WM_APP;
/// The highest level a program may ask for: Windows tells it first, while the other windows are
/// still open.
const FIRST_TO_KNOW: u32 = 0x3FF;

/// What the message loop tells the application.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Input(SurfaceId, Input),
    /// Sent at a fixed pace, to feed the guardian and refresh the clock.
    Heartbeat,
    /// A worker thread called [`Waker::wake`].
    Woken,
    /// The Windows taskbar has just been hidden, at the start or after Explorer restarted.
    TaskbarHidden,
}

/// The application driven by [`run`]. Events never interrupt each other.
pub trait Application {
    fn handle(&mut self, event: Event);

    /// Draws the next animation step. Returns true while another one is needed.
    fn animate(&mut self) -> bool;
}

/// Wakes the UI thread from a worker thread.
#[derive(Debug, Clone, Copy)]
pub struct Waker(isize);

impl Waker {
    /// Does nothing once Ledge is closing.
    pub fn wake(self) {
        // SAFETY: WM_WAKE carries no pointer; a stale handle only makes the call fail.
        let _posted =
            unsafe { PostMessageW(Some(window_from(self.0)), WM_WAKE, WPARAM(0), LPARAM(0)) };
    }
}

/// What Windows tells about the end of the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEnd {
    /// The user signs out, restarts or shuts down. The other windows are still open.
    Asked,
    /// A program refused: the session goes on.
    Cancelled,
}

type SessionEndCallback = Rc<dyn Fn(SessionEnd)>;

/// Calls `callback` on this thread when the session is about to end. Windows waits for it and may
/// end the process soon after, so it must be short. It must not touch the application, which may
/// be busy with an event.
///
/// # Errors
/// Fails when Windows refuses to tell Ledge before the other programs.
pub fn on_session_end(callback: impl Fn(SessionEnd) + 'static) -> Result<()> {
    SESSION_END.set(Some(Rc::new(callback)));
    // SAFETY: takes no pointer.
    Ok(unsafe { SetProcessShutdownParameters(FIRST_TO_KNOW, 0) }?)
}

fn tell_session_end(end: SessionEnd) {
    if let Some(callback) = SESSION_END.with_borrow(Clone::clone) {
        callback(end);
    }
}

struct Shell {
    journal: PathBuf,
    taskbar_created: u32,
    show_hook: Option<ShowHook>,
    /// False from a failure to hide a new taskbar until the next heartbeat succeeds.
    is_taskbar_hidden: bool,
}

thread_local! {
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
    static SESSION_END: RefCell<Option<SessionEndCallback>> = const { RefCell::new(None) };
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
}

/// Hides the taskbar, then runs the application until Ledge is asked to close.
/// `start` builds the application on this thread.
///
/// # Errors
/// Fails when the taskbar cannot be hidden, or when the window or the application cannot start.
pub fn run<A: Application, E: From<Error>>(
    journal: &Path,
    heartbeat: Duration,
    start: impl FnOnce(Waker) -> std::result::Result<A, E>,
) -> std::result::Result<(), E> {
    // SAFETY: called before any window exists, as Windows requires. It fails only when the
    // manifest already set the same awareness.
    let _set = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // SAFETY: the name is a static null-terminated string.
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    SHELL.set(Some(Shell {
        journal: journal.to_owned(),
        taskbar_created,
        show_hook: None,
        is_taskbar_hidden: true,
    }));
    let window = create_window()?;
    let period = u32::try_from(heartbeat.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: `window` belongs to this thread; no callback pointer is passed.
    if unsafe { SetTimer(Some(window), HEARTBEAT_TIMER, period, None) } == 0 {
        return Err(last_error().into());
    }
    // The bar must work before the taskbar goes away.
    let mut application = start(Waker(window.0 as isize))?;
    let outcome = conceal_taskbar().and_then(|()| {
        application.handle(Event::TaskbarHidden);
        message_loop(&mut application)
    });
    // Dropping the shell removes the hook before the caller restores the taskbar.
    SHELL.set(None);
    Ok(outcome?)
}

pub(crate) fn queue_input(surface: SurfaceId, input: Input) {
    queue(Event::Input(surface, input));
}

fn queue(event: Event) {
    EVENTS.with_borrow_mut(|events| events.push_back(event));
}

fn window_from(handle: isize) -> HWND {
    HWND(handle as *mut core::ffi::c_void)
}

fn last_error() -> Error {
    windows::core::Error::from_thread().into()
}

/// Asks the running Ledge to close. Returns false when there is none.
///
/// # Errors
/// Fails when Windows refuses to post the message.
pub fn request_close() -> Result<bool> {
    // SAFETY: the class name is a static null-terminated string.
    let Ok(window) = (unsafe { FindWindowW(WINDOW_CLASS, None) }) else {
        return Ok(false);
    };
    // SAFETY: WM_CLOSE carries no pointer; a stale handle makes the call fail.
    unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }?;
    Ok(true)
}

/// Watches Explorer for a taskbar that shows itself again.
struct ShowHook(HWINEVENTHOOK);

impl ShowHook {
    fn install() -> Result<Self> {
        let process = taskbar::explorer_process().ok_or(Error::TaskbarNotFound)?;
        // SAFETY: `on_show` has the required signature and is never unloaded.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_SHOW,
                None,
                Some(on_show),
                process,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_invalid() {
            return Err(windows::core::Error::from_thread().into());
        }
        Ok(Self(hook))
    }
}

impl Drop for ShowHook {
    fn drop(&mut self) {
        // SAFETY: the hook is owned by this value and removed only here.
        let _removed = unsafe { UnhookWinEvent(self.0) };
    }
}

/// Hides the taskbar and watches the current Explorer process.
fn conceal_taskbar() -> Result<()> {
    let hook = ShowHook::install()?;
    let journal = SHELL.with_borrow_mut(|shell| {
        shell.as_mut().map(|shell| {
            shell.show_hook = Some(hook);
            shell.journal.clone()
        })
    });
    journal.map_or(Ok(()), |journal| taskbar::hide(&journal))
}

/// Explorer may announce its taskbar before it is ready: a failure is tried again at the next
/// heartbeat.
fn conceal_new_taskbar() {
    let outcome = conceal_taskbar();
    SHELL.with_borrow_mut(|shell| {
        if let Some(shell) = shell {
            shell.is_taskbar_hidden = outcome.is_ok();
        }
    });
    match outcome {
        Ok(()) => queue(Event::TaskbarHidden),
        Err(error) => eprintln!("ledge: cannot hide the new taskbar yet: {error}"),
    }
}

/// Called at each heartbeat: hides a taskbar that could not be hidden, or that Windows showed again.
fn watch_taskbar() {
    if !is_taskbar_hidden() {
        conceal_new_taskbar();
    } else if may_hide_taskbar()
        && taskbar::is_visible()
        && let Err(error) = conceal_taskbar()
    {
        eprintln!("ledge: the taskbar is back and cannot be hidden: {error}");
    }
}

fn is_taskbar_hidden() -> bool {
    SHELL.with_borrow(|shell| shell.as_ref().is_none_or(|shell| shell.is_taskbar_hidden))
}

fn create_window() -> Result<HWND> {
    // SAFETY: a null name returns this executable's module.
    let module = unsafe { GetModuleHandleW(None) }?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_procedure),
        hInstance: module.into(),
        lpszClassName: WINDOW_CLASS,
        ..Default::default()
    };
    // SAFETY: `class` is fully initialised and its strings are static.
    if unsafe { RegisterClassW(&raw const class) } == 0 {
        return Err(windows::core::Error::from_thread().into());
    }
    // A message-only window would not receive the TaskbarCreated broadcast.
    // SAFETY: the class was registered above and no creation data is passed.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            WINDOW_CLASS,
            w!("Ledge"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        )
    }?;
    Ok(window)
}

fn message_loop(application: &mut impl Application) -> Result<()> {
    let mut animating = false;
    let mut message = MSG::default();
    loop {
        if animating {
            surface::wait_for_frame();
        } else {
            // SAFETY: `message` outlives the call, which only writes to it.
            match unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 {
                0 => return Ok(()),
                -1 => return Err(last_error()),
                _ => dispatch(&message),
            }
        }
        // SAFETY: `message` outlives the call, which only writes to it.
        while unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == WM_QUIT {
                return Ok(());
            }
            dispatch(&message);
        }
        while let Some(event) = EVENTS.with_borrow_mut(VecDeque::pop_front) {
            application.handle(event);
        }
        animating = application.animate();
    }
}

fn dispatch(message: &MSG) {
    // SAFETY: `message` was filled in by Windows.
    let _translated = unsafe { TranslateMessage(message) };
    // SAFETY: as above.
    unsafe { DispatchMessageW(message) };
}

extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TIMER if wparam.0 == HEARTBEAT_TIMER => {
            watch_taskbar();
            queue(Event::Heartbeat);
        }
        WM_WAKE => queue(Event::Woken),
        WM_CLOSE => {
            // SAFETY: called on the thread that created `window`.
            let _destroyed = unsafe { DestroyWindow(window) };
        }
        WM_QUERYENDSESSION => {
            tell_session_end(SessionEnd::Asked);
            // Ledge never keeps the user from leaving.
            return LRESULT(1);
        }
        WM_ENDSESSION if wparam.0 == 0 => tell_session_end(SessionEnd::Cancelled),
        // Windows ends the process right after this message: restore now.
        WM_ENDSESSION => {
            let journal =
                SHELL.with_borrow(|shell| shell.as_ref().map(|shell| shell.journal.clone()));
            if let Some(journal) = journal {
                restore_at_sign_out(&journal);
            }
        }
        // SAFETY: posts WM_QUIT to this thread's own queue.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ if is_taskbar_created(message) && !tray::is_own_announcement(wparam) => {
            conceal_new_taskbar();
        }
        // SAFETY: forwards the arguments Windows gave us.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn restore_at_sign_out(journal: &Path) {
    if let Err(error) = taskbar::restore(journal) {
        eprintln!("ledge: cannot restore the taskbar at sign-out: {error}");
    }
    let banners = journal.with_file_name(banners::JOURNAL_FILE);
    if let Err(error) = banners::give_back(&banners) {
        eprintln!("ledge: cannot give the banners back at sign-out: {error}");
    }
}

fn is_taskbar_created(message: u32) -> bool {
    // try_borrow: Windows may call the procedure while the shell is being replaced.
    SHELL.with(|shell| {
        shell.try_borrow().is_ok_and(|shell| {
            shell
                .as_ref()
                .is_some_and(|shell| shell.taskbar_created == message)
        })
    })
}

/// Without a journal, somebody gave the taskbar back to the user: nothing could do it again.
fn may_hide_taskbar() -> bool {
    SHELL.with(|shell| {
        shell
            .try_borrow()
            .is_ok_and(|shell| shell.as_ref().is_some_and(|shell| shell.journal.exists()))
    })
}

extern "system" fn on_show(
    _hook: HWINEVENTHOOK,
    _event: u32,
    window: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if object == OBJID_WINDOW.0 && taskbar::is_taskbar(window) && may_hide_taskbar() {
        taskbar::conceal(window);
    }
}
