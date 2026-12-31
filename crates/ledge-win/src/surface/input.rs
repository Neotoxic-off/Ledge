//! Turns window messages into typed input events.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ops::RangeInclusive,
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{
                ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_RETURN,
                VK_SPACE,
            },
            Shell::ABN_POSCHANGED,
            WindowsAndMessaging::{
                DefWindowProcW, HTTRANSPARENT, IDC_ARROW, LoadCursorW, MA_NOACTIVATE,
                RegisterClassW, WM_CHAR, WM_DISPLAYCHANGE, WM_GETOBJECT, WM_KEYDOWN, WM_KILLFOCUS,
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
                WM_MOUSEWHEEL, WM_NCHITTEST, WM_RBUTTONUP, WM_SETFOCUS, WM_SYSKEYDOWN, WNDCLASSW,
            },
        },
    },
    core::{PCWSTR, w},
};

use super::keys::{Key, KeyPress};
use crate::{
    Result,
    appbar::WM_RESERVATION,
    automation::{self, Assist, WM_ASSIST},
    canvas::{Rect, to_f32},
    shell,
};

pub(super) const WINDOW_CLASS: PCWSTR = w!("Ledge.Surface");
const WM_MOUSELEAVE: u32 = 0x02A3;
const WHEEL_STEP: f32 = 120.0;

/// The first halves of the characters that need two UTF-16 units.
const HIGH_HALVES: RangeInclusive<u16> = 0xD800..=0xDBFF;

thread_local! {
    static HALF: Cell<Option<u16>> = const { Cell::new(None) };
    /// The parts of each window that belong to the windows under it.
    static HOLES: RefCell<HashMap<isize, Vec<Rect>>> = RefCell::default();
}

/// Identifies a surface in the events it sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SurfaceId(pub(crate) isize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// What the user did on a surface. Positions are in real pixels from its top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    Move {
        x: i32,
        y: i32,
    },
    Leave,
    /// The left button went down.
    Press {
        x: i32,
        y: i32,
    },
    Release {
        x: i32,
        y: i32,
        button: Button,
    },
    Wheel {
        x: i32,
        y: i32,
        steps: f32,
        /// The Ctrl key is held.
        has_control: bool,
    },
    Key(KeyPress),
    Text(char),
    FocusLost,
    DisplayChanged,
    /// Another bar appeared, moved or left: the reserved strip must be asked for again.
    ReservationMoved,
    /// A screen reader, or another client of UI Automation, asks for something.
    Assist(Assist),
}

pub(super) fn register_class() -> Result<()> {
    // SAFETY: a null name returns this executable's module.
    let module = unsafe { GetModuleHandleW(None) }?;
    // SAFETY: IDC_ARROW is a system cursor that needs no module.
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_procedure),
        hInstance: module.into(),
        hCursor: cursor,
        lpszClassName: WINDOW_CLASS,
        ..Default::default()
    };
    // SAFETY: `class` is fully initialised and its strings are static.
    if unsafe { RegisterClassW(&raw const class) } == 0 {
        return Err(windows::core::Error::from_thread().into());
    }
    Ok(())
}

/// Gives these parts of the window, in real pixels, to the windows of the bar under it.
pub(super) fn let_through(window: HWND, holes: Vec<Rect>) {
    HOLES.with_borrow_mut(|all| {
        if holes.is_empty() {
            all.remove(&(window.0 as isize));
        } else {
            all.insert(window.0 as isize, holes);
        }
    });
}

/// The position is on the screen, as Windows gives it when it looks for the window under the pointer.
fn is_hole(window: HWND, lparam: LPARAM) -> bool {
    let mut position = POINT {
        x: low_word(lparam.0),
        y: high_word(lparam.0),
    };
    // SAFETY: `position` outlives the call, which only writes to it.
    let _converted =
        unsafe { windows::Win32::Graphics::Gdi::ScreenToClient(window, &raw mut position) };
    let (x, y) = (to_f32(position.x), to_f32(position.y));
    HOLES.with_borrow(|all| {
        all.get(&(window.0 as isize))
            .is_some_and(|holes| holes.iter().any(|hole| hole.contains(x, y)))
    })
}

extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        // Clicking the bar must not take the focus from the user's application.
        return LRESULT(isize::try_from(MA_NOACTIVATE).unwrap_or(0));
    }
    if message == WM_NCHITTEST && is_hole(window, lparam) {
        return LRESULT(isize::try_from(HTTRANSPARENT).unwrap_or(-1));
    }
    if message == WM_GETOBJECT
        && let Some(answer) = automation::answer(window, wparam, lparam)
    {
        return answer;
    }
    if message == WM_SETFOCUS {
        automation::window_got_focus(window);
    }
    let input = pointer_input(window, message, wparam, lparam)
        .or_else(|| keyboard_input(message, wparam, lparam))
        .or_else(|| assist_input(message, wparam, lparam))
        .or_else(|| (message == WM_DISPLAYCHANGE).then_some(Input::DisplayChanged))
        .or_else(|| is_reservation_moved(message, wparam).then_some(Input::ReservationMoved));
    let Some(input) = input else {
        // SAFETY: forwards the arguments Windows gave us.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    shell::queue_input(SurfaceId(window.0 as isize), input);
    if message == WM_SYSKEYDOWN {
        // Windows must know that Alt was part of a shortcut, or releasing it opens a menu.
        // SAFETY: forwards the arguments Windows gave us.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    LRESULT(0)
}

fn assist_input(message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Input> {
    (message == WM_ASSIST)
        .then(|| automation::decode(wparam, lparam))
        .flatten()
}

fn pointer_input(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Input> {
    let (x, y) = (low_word(lparam.0), high_word(lparam.0));
    let release = |button| Input::Release { x, y, button };
    match message {
        WM_MOUSEMOVE => {
            track_leave(window);
            Some(Input::Move { x, y })
        }
        WM_MOUSELEAVE => Some(Input::Leave),
        WM_LBUTTONDOWN => {
            // Keeps receiving moves while a drag leaves the window.
            // SAFETY: the window is live and owned by this thread.
            let _previous = unsafe { SetCapture(window) };
            Some(Input::Press { x, y })
        }
        WM_LBUTTONUP => {
            // SAFETY: releasing without a capture is harmless.
            let _released = unsafe { ReleaseCapture() };
            Some(release(Button::Left))
        }
        WM_RBUTTONUP => Some(release(Button::Right)),
        WM_MBUTTONUP => Some(release(Button::Middle)),
        WM_MOUSEWHEEL => Some(wheel(window, wparam, x, y)),
        _ => None,
    }
}

/// The flag of the Ctrl key in a mouse message.
const MK_CONTROL: usize = 0x0008;

fn is_reservation_moved(message: u32, wparam: WPARAM) -> bool {
    message == WM_RESERVATION && u32::try_from(wparam.0) == Ok(ABN_POSCHANGED)
}

fn keyboard_input(message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Input> {
    match message {
        WM_KEYDOWN if is_confirmation(wparam) && is_repeated(lparam) => None,
        WM_KEYDOWN => key_press(wparam).map(Input::Key),
        // The other keys with Alt belong to Windows.
        WM_SYSKEYDOWN => key_press(wparam)
            .filter(|press| is_arrow(press.key))
            .map(Input::Key),
        WM_CHAR => u16::try_from(wparam.0)
            .ok()
            .and_then(|unit| HALF.with(|half| complete_character(half, unit)))
            .filter(|character| !character.is_control())
            .map(Input::Text),
        WM_KILLFOCUS => Some(Input::FocusLost),
        _ => None,
    }
}

fn key_press(wparam: WPARAM) -> Option<KeyPress> {
    u16::try_from(wparam.0).ok().and_then(KeyPress::from_code)
}

const fn is_arrow(key: Key) -> bool {
    matches!(key, Key::Left | Key::Right | Key::Up | Key::Down)
}

/// Enter or Space held down must not confirm a question that its first press asked.
fn is_confirmation(wparam: WPARAM) -> bool {
    [VK_RETURN, VK_SPACE]
        .map(|key| usize::from(key.0))
        .contains(&wparam.0)
}

/// True while a key is held down: Windows sends the same message again.
fn is_repeated(lparam: LPARAM) -> bool {
    const PREVIOUS_STATE: isize = 1 << 30;
    lparam.0 & PREVIOUS_STATE != 0
}

/// Windows sends a character outside the first plane in two halves. The first one waits in `half`.
fn complete_character(half: &Cell<Option<u16>>, unit: u16) -> Option<char> {
    let first = half.take();
    if HIGH_HALVES.contains(&unit) {
        half.set(Some(unit));
        return None;
    }
    let units = first.into_iter().chain([unit]);
    char::decode_utf16(units)
        .filter_map(std::result::Result::ok)
        .last()
}

fn wheel(window: HWND, wparam: WPARAM, x: i32, y: i32) -> Input {
    let mut position = POINT { x, y };
    // WM_MOUSEWHEEL is the only mouse message in screen coordinates.
    // SAFETY: `position` outlives the call, which only writes to it.
    let _converted =
        unsafe { windows::Win32::Graphics::Gdi::ScreenToClient(window, &raw mut position) };
    let steps = to_f32(high_word(wparam.0.cast_signed())) / WHEEL_STEP;
    Input::Wheel {
        x: position.x,
        y: position.y,
        steps,
        has_control: wparam.0 & MK_CONTROL != 0,
    }
}

fn track_leave(window: HWND) {
    let mut request = TRACKMOUSEEVENT {
        cbSize: u32::try_from(size_of::<TRACKMOUSEEVENT>()).unwrap_or(0),
        dwFlags: TME_LEAVE,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    // Without it the hover highlight would only stay a little longer, so failure is harmless.
    // SAFETY: `request` outlives the call and is fully initialised.
    let _tracked = unsafe { TrackMouseEvent(&raw mut request) };
}

/// The signed 16-bit coordinate in the low half of a message parameter.
fn low_word(value: isize) -> i32 {
    let bytes = value.to_le_bytes();
    i32::from(i16::from_le_bytes([bytes[0], bytes[1]]))
}

fn high_word(value: isize) -> i32 {
    low_word(value >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_keep_negative_coordinates() {
        let packed = isize::try_from((0xFFF0_u32 << 16) | 0xFFFE).unwrap_or(0);
        assert_eq!((low_word(packed), high_word(packed)), (-2, -16));
    }

    #[test]
    fn two_halves_make_one_character() {
        let half = Cell::new(None);
        let typed = |unit| complete_character(&half, unit);
        assert_eq!(typed(0x61), Some('a'));
        assert_eq!((typed(0xD83D), typed(0xDE00)), (None, Some('\u{1F600}')));
        // A half on its own is dropped.
        assert_eq!((typed(0xD83D), typed(0x62)), (None, Some('b')));
        assert_eq!(typed(0xDE00), None);
    }
}
