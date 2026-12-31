//! Windows of other programs that Ledge hides, keeps in front or makes see-through. Each one is
//! written on disk before it changes, so that it comes back even when Ledge ends on an error.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use windows::Win32::{
    Foundation::{COLORREF, HWND},
    Graphics::Gdi::{RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow},
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, HWND_NOTOPMOST, HWND_TOPMOST, IsWindowVisible, LWA_ALPHA,
        SHOW_WINDOW_CMD, SW_HIDE, SW_SHOWNA, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOOWNERZORDER, SWP_NOSIZE, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
        ShowWindow, WS_EX_LAYERED,
    },
};

use super::{
    WindowId, WindowState,
    control::{check_responds, show},
    describe::{extended_style, process_of},
    maximise, move_to, normal_bounds, state,
};
use crate::{Error, Result, journal, process::ProcessId, shell_desktops, surface::Bounds};

const HIDDEN_FILE: &str = "hidden-windows.json";
const FRONT_FILE: &str = "front-windows.json";
const FADED_FILE: &str = "faded-windows.json";
const FULL_PERCENT: u16 = 100;

/// What is lent, each kind with a journal of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoanKind {
    /// Off the screen, in the scratchpad.
    Hidden,
    /// In front of the others.
    Front,
    /// See-through.
    Faded,
}

impl LoanKind {
    const ALL: [Self; 3] = [Self::Hidden, Self::Front, Self::Faded];

    const fn file(self) -> &'static str {
        match self {
            Self::Hidden => HIDDEN_FILE,
            Self::Front => FRONT_FILE,
            Self::Faded => FADED_FILE,
        }
    }
}

/// How to undo a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Undo {
    Show(FormerPlace),
    /// Behind the others, and on one desktop again.
    Release,
    MakeOpaque,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct FormerPlace {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    is_maximised: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Loan {
    window: usize,
    /// Windows gives the number of a closed window to another one: the program tells them apart.
    process: u32,
    undo: Undo,
}

impl Loan {
    fn window(&self) -> WindowId {
        WindowId(self.window)
    }

    fn is_open(&self) -> bool {
        self.process != 0 && process_of(self.window().handle()) == ProcessId(self.process)
    }

    /// A window that closed needs nothing.
    fn end(&self) -> Result<()> {
        if !self.is_open() {
            return Ok(());
        }
        let window = self.window();
        match self.undo {
            Undo::Show(place) => bring_back(window, place),
            Undo::Release => release(window),
            Undo::MakeOpaque => make_opaque(window.handle()),
        }
    }
}

/// The windows lent in one way.
pub struct Loans {
    kind: LoanKind,
    journal: PathBuf,
    all: Vec<Loan>,
}

impl Loans {
    /// Starts with the windows that [`give_all_back`] could not give back, if any.
    #[must_use]
    pub fn open(folder: &Path, kind: LoanKind) -> Self {
        let journal = folder.join(kind.file());
        let left = journal::read(&journal).unwrap_or_else(|error| {
            eprintln!("ledge: {error}");
            None
        });
        Self {
            kind,
            journal,
            all: left.unwrap_or_default(),
        }
    }

    /// From the oldest loan to the latest.
    pub fn windows(&self) -> impl DoubleEndedIterator<Item = WindowId> + '_ {
        self.all.iter().map(Loan::window)
    }

    #[must_use]
    pub fn has(&self, window: WindowId) -> bool {
        self.windows().any(|known| known == window)
    }

    /// Borrows a window: hides it, keeps it in front, or makes it ready for [`set_opacity`].
    ///
    /// # Errors
    /// Fails when the window is gone or elevated, when it already has what is asked, or when the
    /// journal cannot be written. Nothing has changed then.
    pub fn take(&mut self, window: WindowId) -> Result<()> {
        if self.has(window) {
            return Ok(());
        }
        let handle = window.handle();
        check_responds(handle)?;
        self.all.push(Loan {
            window: window.0,
            process: process_of(handle).0,
            undo: self.undo_of(window)?,
        });
        let taken = self.save().and_then(|()| match self.kind {
            LoanKind::Hidden => hide(window),
            LoanKind::Front => keep_in_front(window),
            LoanKind::Faded => add_layer(handle),
        });
        if taken.is_err() {
            self.all.pop();
            self.save()?;
        }
        taken
    }

    fn undo_of(&self, window: WindowId) -> Result<Undo> {
        let is_taken = match self.kind {
            LoanKind::Hidden => return former_place(window).map(Undo::Show),
            LoanKind::Front => super::is_topmost(window),
            LoanKind::Faded => extended_style(window.handle()).contains(WS_EX_LAYERED),
        };
        if is_taken {
            return Err(Error::WindowTaken);
        }
        Ok(match self.kind {
            LoanKind::Front => Undo::Release,
            _ => Undo::MakeOpaque,
        })
    }

    /// Gives a window back as it was. Does nothing for one that was not lent.
    ///
    /// # Errors
    /// Fails when the window refuses, or when the journal cannot be written.
    pub fn end(&mut self, window: WindowId) -> Result<()> {
        let Some(index) = self.windows().position(|known| known == window) else {
            return Ok(());
        };
        self.all[index].end()?;
        self.all.remove(index);
        self.save()
    }

    /// Forgets the windows that closed.
    pub fn forget_closed(&mut self) {
        let count = self.all.len();
        self.all.retain(Loan::is_open);
        if self.all.len() != count
            && let Err(error) = self.save()
        {
            eprintln!("ledge: {error}");
        }
    }

    fn save(&self) -> Result<()> {
        if self.all.is_empty() {
            journal::delete(&self.journal)
        } else {
            journal::write(&self.journal, &self.all)
        }
    }
}

/// Gives back every window that a Ledge which has ended had taken.
///
/// # Errors
/// Fails with the first window that refuses, once every other one is back.
pub fn give_all_back(folder: &Path) -> Result<()> {
    let outcomes = LoanKind::ALL.map(|kind| give_back(&folder.join(kind.file())));
    outcomes.into_iter().collect()
}

fn give_back(journal: &Path) -> Result<()> {
    let Some(loans) = journal::read::<Vec<Loan>>(journal)? else {
        return Ok(());
    };
    let (mut kept, mut outcome) = (Vec::new(), Ok(()));
    for loan in loans {
        if let Err(error) = loan.end() {
            kept.push(loan);
            outcome = Err(error);
        }
    }
    if kept.is_empty() {
        return journal::delete(journal);
    }
    // They are tried again when Ledge starts.
    journal::write(journal, &kept)?;
    outcome
}

/// Whether any part of the window could be seen. False for one that is hidden or minimised.
#[must_use]
pub fn is_shown(window: WindowId) -> bool {
    // SAFETY: accepts any handle and only reads.
    let is_visible = unsafe { IsWindowVisible(window.handle()) }.as_bool();
    is_visible && state(window) != WindowState::Minimised
}

/// Hides a window. Only a window of [`Loans`] may be hidden: it comes back when Ledge ends.
///
/// # Errors
/// Fails when the window is gone, elevated or does not respond.
pub fn hide(window: WindowId) -> Result<()> {
    set_shown(window, SW_HIDE)
}

/// Shows a hidden window without giving it the keyboard.
///
/// # Errors
/// Fails when the window is gone, elevated or does not respond.
pub fn unhide(window: WindowId) -> Result<()> {
    set_shown(window, SW_SHOWNA)
}

/// Waits for the program, so that the window is there, or gone, when this returns.
fn set_shown(window: WindowId, command: SHOW_WINDOW_CMD) -> Result<()> {
    let handle = window.handle();
    check_responds(handle)?;
    // SAFETY: a stale or protected window only makes the call a no-op.
    let _was_visible = unsafe { ShowWindow(handle, command) };
    // SAFETY: accepts any handle and only reads.
    let is_visible = unsafe { IsWindowVisible(handle) }.as_bool();
    if is_visible == (command == SW_SHOWNA) {
        Ok(())
    } else {
        Err(Error::WindowRefused)
    }
}

fn former_place(window: WindowId) -> Result<FormerPlace> {
    let Bounds {
        x,
        y,
        width,
        height,
    } = normal_bounds(window)?;
    Ok(FormerPlace {
        x,
        y,
        width,
        height,
        is_maximised: state(window) == WindowState::Maximised,
    })
}

fn bring_back(window: WindowId, place: FormerPlace) -> Result<()> {
    if check_responds(window.handle()).is_err() {
        // Its place matters less than the window: this does not wait for the program.
        return show(window, SW_SHOWNA);
    }
    unhide(window)?;
    let bounds = Bounds {
        x: place.x,
        y: place.y,
        width: place.width,
        height: place.height,
    };
    move_to(window, bounds)?;
    if place.is_maximised {
        return maximise(window);
    }
    Ok(())
}

fn keep_in_front(window: WindowId) -> Result<()> {
    set_level(window, HWND_TOPMOST)?;
    // Windows has no documented way for this: without it the window stays on its desktop.
    if let Err(error) = shell_desktops::show_everywhere(window) {
        eprintln!("ledge: a pinned window stays on its desktop: {error}");
    }
    Ok(())
}

fn release(window: WindowId) -> Result<()> {
    if let Err(error) = shell_desktops::show_on_one(window) {
        eprintln!("ledge: a pinned window may still be on every desktop: {error}");
    }
    set_level(window, HWND_NOTOPMOST)
}

fn set_level(window: WindowId, level: HWND) -> Result<()> {
    // SAFETY: a stale or protected window makes the call fail.
    unsafe {
        SetWindowPos(
            window.handle(),
            Some(level),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
        )
    }?;
    Ok(())
}

/// Changes how much a window of [`Loans`] hides what is behind it.
///
/// # Errors
/// Fails when the window is gone or was not borrowed for this.
pub fn set_opacity(window: WindowId, percent: u8) -> Result<()> {
    let alpha = u16::from(percent.min(100)) * u16::from(u8::MAX) / FULL_PERCENT;
    set_alpha(window.handle(), u8::try_from(alpha).unwrap_or(u8::MAX))
}

fn set_alpha(window: HWND, alpha: u8) -> Result<()> {
    // SAFETY: accepts any handle; it fails on one that is gone or has no layer.
    unsafe { SetLayeredWindowAttributes(window, COLORREF(0), alpha, LWA_ALPHA) }?;
    Ok(())
}

fn add_layer(window: HWND) -> Result<()> {
    change_style(window, |style| style | layer_bit())?;
    // A window with a new layer shows nothing until it has an opacity.
    set_alpha(window, u8::MAX)
}

fn make_opaque(window: HWND) -> Result<()> {
    check_responds(window)?;
    // It may have no layer any more: only the style counts.
    let _is_opaque = set_alpha(window, u8::MAX);
    change_style(window, |style| style & !layer_bit())?;
    // SAFETY: accepts any handle; no rectangle and no region means the whole window.
    let _is_drawn = unsafe {
        RedrawWindow(
            Some(window),
            None,
            None,
            RDW_ERASE | RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN,
        )
    };
    Ok(())
}

const fn layer_bit() -> isize {
    WS_EX_LAYERED.0.cast_signed() as isize
}

fn change_style(window: HWND, change: impl FnOnce(isize) -> isize) -> Result<()> {
    // SAFETY: accepts any handle and only reads.
    let wanted = change(unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) });
    // SAFETY: only the bit of the layer changes.
    unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, wanted) };
    // SAFETY: accepts any handle and only reads.
    let taken = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    if (taken ^ wanted) & layer_bit() == 0 {
        Ok(())
    } else {
        Err(Error::WindowRefused)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use windows::core::w;

    use super::*;
    use crate::windows_list::{is_topmost, test_window::TestWindow, visible_bounds};

    /// A folder of its own for each test, deleted at the end.
    struct TestFolder(PathBuf);

    impl TestFolder {
        fn create(name: &str) -> Result<Self> {
            let folder = std::env::temp_dir().join(format!("ledge-{name}-{}", std::process::id()));
            fs::create_dir_all(&folder)?;
            Ok(Self(folder))
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            let _is_deleted = fs::remove_dir_all(&self.0);
        }
    }

    const PLACE: Bounds = Bounds {
        x: -19_000,
        y: -19_000,
        width: 640,
        height: 480,
    };

    #[test]
    fn a_hidden_window_comes_back_where_it_was_after_a_crash() -> Result<()> {
        let folder = TestFolder::create("hidden")?;
        let window = TestWindow::create(w!("Ledge hidden test"))?;
        move_to(window.id(), PLACE)?;
        let mut loans = Loans::open(&folder.0, LoanKind::Hidden);
        loans.take(window.id())?;
        assert!(!is_shown(window.id()));
        // Ledge tells by this whether a window is still open.
        assert!(visible_bounds(window.id()).is_ok());
        unhide(window.id())?;
        move_to(
            window.id(),
            Bounds {
                x: -18_000,
                ..PLACE
            },
        )?;
        hide(window.id())?;
        // As if Ledge had ended here: only the journal is left.
        drop(loans);
        give_all_back(&folder.0)?;
        assert!(is_shown(window.id()));
        assert_eq!(visible_bounds(window.id())?, PLACE);
        assert!(!folder.0.join(HIDDEN_FILE).exists());
        Ok(())
    }

    #[test]
    fn a_window_gets_its_own_style_back() -> Result<()> {
        let folder = TestFolder::create("faded")?;
        let window = TestWindow::create(w!("Ledge faded test"))?;
        let mut loans = Loans::open(&folder.0, LoanKind::Faded);
        let style = || extended_style(window.id().handle());
        let before = style();
        assert!(set_opacity(window.id(), 50).is_err());
        loans.take(window.id())?;
        set_opacity(window.id(), 50)?;
        assert_eq!(style(), before | WS_EX_LAYERED);
        // Another program that made its window see-through keeps it.
        let mut others = Loans::open(&folder.0.join("missing"), LoanKind::Faded);
        assert!(matches!(others.take(window.id()), Err(Error::WindowTaken)));
        loans.end(window.id())?;
        assert_eq!(style(), before);
        assert!(!loans.has(window.id()));
        Ok(())
    }

    #[test]
    fn a_window_that_closed_is_forgotten() -> Result<()> {
        let folder = TestFolder::create("closed")?;
        let mut loans = Loans::open(&folder.0, LoanKind::Hidden);
        let window = TestWindow::create(w!("Ledge closed test"))?;
        loans.take(window.id())?;
        drop(window);
        loans.forget_closed();
        assert_eq!(loans.windows().count(), 0);
        assert!(!folder.0.join(HIDDEN_FILE).exists());
        Ok(())
    }

    #[test]
    fn a_window_leaves_the_front() -> Result<()> {
        let window = TestWindow::create(w!("Ledge front test"))?;
        set_level(window.id(), HWND_TOPMOST)?;
        assert!(is_topmost(window.id()));
        set_level(window.id(), HWND_NOTOPMOST)?;
        assert!(!is_topmost(window.id()));
        Ok(())
    }
}
