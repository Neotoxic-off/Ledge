//! Files dragged over a surface and dropped on it.

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{OsString, c_void},
    mem::ManuallyDrop,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

use windows::{
    Win32::{
        Foundation::{HWND, POINT, POINTL},
        Graphics::Gdi::ScreenToClient,
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL},
            Ole::{
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE,
                IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
                RevokeDragDrop,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::Shell::{DragQueryFileW, HDROP},
    },
    core::{Ref, implement_decl},
};

use super::SurfaceId;
use crate::Result;

/// Asks `DragQueryFileW` for the number of files.
const COUNT: u32 = u32::MAX;

/// What the user does with files over a surface. Positions are in real pixels from its top left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDrag {
    Over { x: i32, y: i32 },
    Left,
    Dropped { x: i32, y: i32, files: Vec<PathBuf> },
}

type Callback = Rc<dyn Fn(FileDrag)>;

thread_local! {
    static CALLBACKS: RefCell<HashMap<SurfaceId, Callback>> = RefCell::default();
}

/// COM wants an object that any thread could call. Windows calls it on the thread of the window
/// only, where the callback is.
struct Target {
    surface: SurfaceId,
    /// False while something else than files is dragged.
    has_files: AtomicBool,
}

implement_decl! {
    impl Target as Target_Impl: [IDropTarget]
}

pub(super) fn accept(window: HWND, callback: impl Fn(FileDrag) + 'static) -> Result<()> {
    // Windows counts these calls. The thread of the surfaces needs OLE until Ledge closes.
    // SAFETY: the reserved parameter is absent.
    unsafe { OleInitialize(None) }?;
    let surface = SurfaceId(window.0 as isize);
    let target: IDropTarget = Target {
        surface,
        has_files: AtomicBool::new(false),
    }
    .into();
    // SAFETY: the window is live and owned by this thread; `refuse` ends the subscription.
    unsafe { RegisterDragDrop(window, &target) }?;
    CALLBACKS.with_borrow_mut(|callbacks| callbacks.insert(surface, Rc::new(callback)));
    Ok(())
}

pub(super) fn refuse(window: HWND) {
    let surface = SurfaceId(window.0 as isize);
    CALLBACKS.with_borrow_mut(|callbacks| callbacks.remove(&surface));
    // It fails when the surface takes no file.
    // SAFETY: the window is live and owned by this thread.
    let _refused = unsafe { RevokeDragDrop(window) };
}

impl Target {
    fn tell(&self, drag: FileDrag) {
        let callback = CALLBACKS.with_borrow(|callbacks| callbacks.get(&self.surface).cloned());
        if let Some(callback) = callback {
            callback(drag);
        }
    }

    fn has_files(&self) -> bool {
        self.has_files.load(Ordering::Relaxed)
    }

    fn place(&self, point: POINTL) -> (i32, i32) {
        let mut place = POINT {
            x: point.x,
            y: point.y,
        };
        let window = HWND(self.surface.0 as *mut c_void);
        // SAFETY: `place` outlives the call, which only writes to it.
        let _is_converted = unsafe { ScreenToClient(window, &raw mut place) };
        (place.x, place.y)
    }

    fn hover(&self, point: POINTL, effect: *mut DROPEFFECT) {
        // SAFETY: Windows passes null or a value that lives until the method returns.
        if let Some(effect) = unsafe { effect.as_mut() } {
            *effect = if self.has_files() {
                answer(*effect)
            } else {
                DROPEFFECT_NONE
            };
        }
        if self.has_files() {
            let (x, y) = self.place(point);
            self.tell(FileDrag::Over { x, y });
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let has_files = data.ok().is_ok_and(holds_files);
        self.has_files.store(has_files, Ordering::Relaxed);
        self.hover(*point, effect);
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        self.hover(*point, effect);
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        if self.has_files.swap(false, Ordering::Relaxed) {
            self.tell(FileDrag::Left);
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        self.hover(*point, effect);
        self.has_files.store(false, Ordering::Relaxed);
        let files = data
            .ok()
            .and_then(files_of)
            .inspect_err(|_| self.tell(FileDrag::Left))?;
        let (x, y) = self.place(*point);
        self.tell(FileDrag::Dropped { x, y, files });
        Ok(())
    }
}

/// Never a move, after which the source would delete its files.
const fn answer(allowed: DROPEFFECT) -> DROPEFFECT {
    if allowed.contains(DROPEFFECT_LINK) {
        DROPEFFECT_LINK
    } else if allowed.contains(DROPEFFECT_COPY) {
        DROPEFFECT_COPY
    } else {
        DROPEFFECT_NONE
    }
}

/// A list of files, in memory.
const fn list_of_files() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0.cast_unsigned(),
    }
}

fn holds_files(data: &IDataObject) -> bool {
    let wanted = list_of_files();
    // SAFETY: the object is live and the description is complete.
    unsafe { data.QueryGetData(&raw const wanted) }.is_ok()
}

fn files_of(data: &IDataObject) -> windows::core::Result<Vec<PathBuf>> {
    let wanted = list_of_files();
    // SAFETY: the object is live and the description is complete.
    let mut medium = ManuallyDrop::new(unsafe { data.GetData(&raw const wanted) }?);
    // SAFETY: only memory was asked for, so this is the field in use.
    let memory = unsafe { medium.u.hGlobal };
    let list = HDROP(memory.0);
    // SAFETY: the list is valid; without a buffer the call only counts.
    let count = unsafe { DragQueryFileW(list, COUNT, None) };
    let files = (0..count).map(|index| file_at(list, index)).collect();
    // SAFETY: the medium was given to us and is not used afterwards.
    unsafe { ReleaseStgMedium(&raw mut *medium) };
    Ok(files)
}

fn file_at(list: HDROP, index: u32) -> PathBuf {
    // SAFETY: the list is valid; without a buffer the call returns the length.
    let length = unsafe { DragQueryFileW(list, index, None) };
    let mut buffer = vec![0_u16; usize::try_from(length).unwrap_or(0) + 1];
    // SAFETY: the list is valid; the buffer outlives the call, which receives its length.
    let written = unsafe { DragQueryFileW(list, index, Some(&mut buffer)) };
    buffer.truncate(usize::try_from(written).unwrap_or(0));
    PathBuf::from(OsString::from_wide(&buffer))
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Ole::DROPEFFECT_MOVE;

    use super::*;

    #[test]
    fn dropped_files_are_never_moved() {
        let all = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
        assert_eq!(answer(all), DROPEFFECT_LINK);
        assert_eq!(answer(DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert_eq!(answer(DROPEFFECT_MOVE), DROPEFFECT_NONE);
    }
}
