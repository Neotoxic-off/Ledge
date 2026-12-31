//! Turns window messages into typed input events.

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{
                ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
            },
            Shell::ABN_POSCHANGED,
            WindowsAndMessaging::{
                DefWindowProcW, IDC_ARROW, LoadCursorW, MA_NOACTIVATE, RegisterClassW, WM_CHAR,
                WM_DISPLAYCHANGE, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP,
                WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP,
                WNDCLASSW,
            },
        },
    },
    core::{PCWSTR, w},
};

use crate::appbar::WM_RESERVATION;
use crate::{Result, canvas::to_f32, shell};

pub(super) const WINDOW_CLASS: PCWSTR = w!("Ledge.Surface");
const WM_MOUSELEAVE: u32 = 0x02A3;
const WHEEL_STEP: f32 = 120.0;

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
    },
    /// A virtual-key code.
    Key(u16),
    Text(char),
    FocusLost,
    DisplayChanged,
    /// Another bar appeared, moved or left: the reserved strip must be asked for again.
    ReservationMoved,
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
    let input = pointer_input(window, message, wparam, lparam)
        .or_else(|| keyboard_input(message, wparam))
        .or_else(|| (message == WM_DISPLAYCHANGE).then_some(Input::DisplayChanged))
        .or_else(|| is_reservation_moved(message, wparam).then_some(Input::ReservationMoved));
    let Some(input) = input else {
        // SAFETY: forwards the arguments Windows gave us.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    shell::queue_input(SurfaceId(window.0 as isize), input);
    LRESULT(0)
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

fn is_reservation_moved(message: u32, wparam: WPARAM) -> bool {
    message == WM_RESERVATION && u32::try_from(wparam.0) == Ok(ABN_POSCHANGED)
}

fn keyboard_input(message: u32, wparam: WPARAM) -> Option<Input> {
    match message {
        WM_KEYDOWN => u16::try_from(wparam.0).ok().map(Input::Key),
        WM_CHAR => u32::try_from(wparam.0)
            .ok()
            .and_then(char::from_u32)
            .filter(|character| !character.is_control())
            .map(Input::Text),
        WM_KILLFOCUS => Some(Input::FocusLost),
        _ => None,
    }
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
}
