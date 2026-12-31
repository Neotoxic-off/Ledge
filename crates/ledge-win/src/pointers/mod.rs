//! Replaces the mouse pointers of Windows, until they are restored.
//!
//! Nothing is written to the registry: the user's own pointers also come back at the next sign-in.

mod animation;
mod image;

use std::{fs, path::Path};

use windows::{
    Win32::UI::WindowsAndMessaging::{
        HCURSOR, IMAGE_CURSOR, LR_LOADFROMFILE, LoadImageW, OCR_APPSTARTING, OCR_CROSS, OCR_HAND,
        OCR_HELP, OCR_IBEAM, OCR_NO, OCR_NORMAL, OCR_SIZEALL, OCR_SIZENESW, OCR_SIZENS,
        OCR_SIZENWSE, OCR_SIZEWE, OCR_UP, OCR_WAIT, SPI_SETCURSORS, SYSTEM_CURSOR_ID,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetSystemCursor, SystemParametersInfoW,
    },
    core::{HSTRING, Owned},
};

pub use animation::FrameTime;
pub use image::{Hotspot, PointerImage};

use crate::{Error, Result};

/// `OCR_NWPEN`, `IDC_PIN` and `IDC_PERSON`: they have no constant of this type.
const PEN_ID: SYSTEM_CURSOR_ID = SYSTEM_CURSOR_ID(32_631);
const PIN_ID: SYSTEM_CURSOR_ID = SYSTEM_CURSOR_ID(32_671);
const PERSON_ID: SYSTEM_CURSOR_ID = SYSTEM_CURSOR_ID(32_672);

/// The pointers listed in the mouse settings of Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerShape {
    Arrow,
    Help,
    WorkingInBackground,
    Busy,
    Precision,
    Text,
    Handwriting,
    Unavailable,
    ResizeVertical,
    ResizeHorizontal,
    ResizeFallingDiagonal,
    ResizeRisingDiagonal,
    Move,
    AlternateSelect,
    Link,
    Location,
    Person,
}

impl PointerShape {
    pub const ALL: [Self; 17] = [
        Self::Arrow,
        Self::Help,
        Self::WorkingInBackground,
        Self::Busy,
        Self::Precision,
        Self::Text,
        Self::Handwriting,
        Self::Unavailable,
        Self::ResizeVertical,
        Self::ResizeHorizontal,
        Self::ResizeFallingDiagonal,
        Self::ResizeRisingDiagonal,
        Self::Move,
        Self::AlternateSelect,
        Self::Link,
        Self::Location,
        Self::Person,
    ];

    fn id(self) -> SYSTEM_CURSOR_ID {
        match self {
            Self::Arrow => OCR_NORMAL,
            Self::Help => OCR_HELP,
            Self::WorkingInBackground => OCR_APPSTARTING,
            Self::Busy => OCR_WAIT,
            Self::Precision => OCR_CROSS,
            Self::Text => OCR_IBEAM,
            Self::Handwriting => PEN_ID,
            Self::Unavailable => OCR_NO,
            Self::ResizeVertical => OCR_SIZENS,
            Self::ResizeHorizontal => OCR_SIZEWE,
            Self::ResizeFallingDiagonal => OCR_SIZENWSE,
            Self::ResizeRisingDiagonal => OCR_SIZENESW,
            Self::Move => OCR_SIZEALL,
            Self::AlternateSelect => OCR_UP,
            Self::Link => OCR_HAND,
            Self::Location => PIN_ID,
            Self::Person => PERSON_ID,
        }
    }
}

/// The side of a pointer loaded from a file, in real pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointerSize(pub u32);

/// Replaces a pointer with an image, in every program.
///
/// # Errors
/// Fails when the image does not have the size it announces or when Windows refuses it.
pub fn replace_with_image(shape: PointerShape, image: &PointerImage) -> Result<()> {
    install(shape, image::create_cursor(image)?)
}

/// Replaces a pointer with images that follow each other, in every program. Windows only reads them
/// from a file: `scratch` is written, then deleted.
///
/// # Errors
/// Fails when the images are not squares of the same size, when `scratch` cannot be written or when
/// Windows refuses the pointer.
pub fn replace_with_frames(
    shape: PointerShape,
    (frames, time): (&[PointerImage], FrameTime),
    scratch: &Path,
) -> Result<()> {
    let side = frames.first().ok_or(Error::PointerImage)?.width;
    if frames.iter().any(|frame| frame.width != side) {
        return Err(Error::PointerImage);
    }
    let file = animation::animated_file(frames, time)?;
    fs::write(scratch, file).map_err(Error::PointerFile)?;
    let replaced = replace_with_file(shape, scratch, PointerSize(side));
    let deleted = fs::remove_file(scratch).map_err(Error::PointerFile);
    replaced.and(deleted)
}

/// Replaces a pointer with a `.cur` or `.ani` file, in every program.
///
/// # Errors
/// Fails when the file is missing or is not a pointer.
pub fn replace_with_file(shape: PointerShape, path: &Path, size: PointerSize) -> Result<()> {
    let edge = i32::try_from(size.0).map_err(|_| Error::PointerImage)?;
    let name = HSTRING::from(path);
    // SAFETY: the name is null-terminated and outlives the call.
    let handle = unsafe { LoadImageW(None, &name, IMAGE_CURSOR, edge, edge, LR_LOADFROMFILE) }?;
    // SAFETY: the pointer was just loaded for us only.
    install(shape, unsafe { Owned::new(HCURSOR(handle.0)) })
}

/// Gives every pointer back the look chosen in the settings of Windows.
///
/// # Errors
/// Fails when Windows cannot load the user's pointers.
pub fn restore() -> Result<()> {
    let no_update = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    // SAFETY: this action takes no data.
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, None, no_update) }?;
    Ok(())
}

fn install(shape: PointerShape, cursor: Owned<HCURSOR>) -> Result<()> {
    // SAFETY: the pointer is valid and is not a shared one.
    unsafe { SetSystemCursor(*cursor, shape.id()) }?;
    // Windows destroys the pointer it was given.
    std::mem::forget(cursor);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::ptr;

    use windows::{
        Win32::UI::WindowsAndMessaging::{CopyIcon, HICON, LoadCursorW},
        core::PCWSTR,
    };

    use super::*;
    use crate::apps::{IconSize, pixels::from_icon};

    /// What a pointer looked like before the test.
    struct Before {
        shape: PointerShape,
        copy: Owned<HCURSOR>,
        pixels: Vec<u8>,
    }

    fn current(shape: PointerShape) -> Result<(HICON, Vec<u8>)> {
        let id = usize::try_from(shape.id().0).unwrap_or(0);
        // SAFETY: the name is the number of a system pointer.
        let cursor = unsafe { LoadCursorW(None, PCWSTR(ptr::without_provenance(id))) }?;
        let icon = HICON(cursor.0);
        Ok((icon, from_icon(icon, IconSize(32))?.pixels))
    }

    fn remember(shape: PointerShape) -> Result<Before> {
        let (icon, pixels) = current(shape)?;
        // SAFETY: the icon is valid.
        let copy = unsafe { CopyIcon(icon) }?;
        // SAFETY: the copy was just made for us only.
        let copy = unsafe { Owned::new(HCURSOR(copy.0)) };
        Ok(Before {
            shape,
            copy,
            pixels,
        })
    }

    fn looks_like(shape: PointerShape, pixels: &[u8]) -> bool {
        current(shape).is_ok_and(|(_, shown)| shown == pixels)
    }

    /// Every pointer is an almost transparent dot during a few milliseconds.
    #[test]
    fn every_pointer_is_replaced_then_restored() -> Result<()> {
        let before = PointerShape::ALL
            .into_iter()
            .map(remember)
            .collect::<Result<Vec<_>>>()?;
        let image = PointerImage {
            width: 32,
            height: 32,
            hotspot: Hotspot { x: 16, y: 16 },
            pixels: [64, 64, 64, 128].repeat(32 * 32),
        };

        let replaced: Vec<Result<()>> = PointerShape::ALL
            .into_iter()
            .map(|shape| replace_with_image(shape, &image))
            .collect();
        let changed = PointerShape::ALL.map(|shape| looks_like(shape, &image.pixels));
        let restored = restore();
        // Another program may have set pointers that are not in the settings: put them back too.
        let mut repaired = Vec::new();
        for Before {
            shape,
            copy,
            pixels,
        } in before
        {
            if !looks_like(shape, &pixels) {
                repaired.push(shape);
                install(shape, copy)?;
            }
        }

        restored?;
        replaced.into_iter().collect::<Result<()>>()?;
        assert_eq!(changed, [true; 17]);
        assert_eq!(repaired, []);
        Ok(())
    }

    #[test]
    fn frames_of_different_sizes_change_nothing() {
        let frame = |side: u32, bytes: usize| PointerImage {
            width: side,
            height: side,
            hotspot: Hotspot { x: 0, y: 0 },
            pixels: vec![0; bytes],
        };
        let frames = [frame(1, 4), frame(2, 16)];
        let path = Path::new(r"C:\Ledge.Test\missing.ani");
        let outcome = replace_with_frames(PointerShape::Busy, (&frames, FrameTime(2)), path);
        assert!(matches!(outcome, Err(Error::PointerImage)));
    }

    #[test]
    fn missing_file_changes_nothing() {
        let path = Path::new(r"C:\Ledge.Test\missing.cur");
        assert!(replace_with_file(PointerShape::Arrow, path, PointerSize(32)).is_err());
    }
}
