//! Turns the icons and bitmaps of Windows into plain pixels.

use std::{ffi::c_void, ptr, slice};

use windows::{
    Win32::{
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, GdiFlush, GetDIBits, GetObjectW, HBITMAP, HDC, SelectObject,
        },
        UI::WindowsAndMessaging::{DI_FLAGS, DI_MASK, DI_NORMAL, DrawIconEx, HICON},
    },
    core::Owned,
};

use super::IconSize;
use crate::{
    Error, Result,
    interop::{last_error, struct_size},
};

const BITS_PER_PIXEL: u16 = 32;
const BYTES_PER_PIXEL: usize = 4;
const ALPHA: usize = 3;
const OPAQUE: u8 = 255;

/// An image of 4 bytes per pixel, from the top left: blue, green, red (premultiplied) and alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The frame that Windows draws around a small icon is this close to the border: one part of so many of the side.
const FRAME_SHARE: usize = 16;

impl Icon {
    /// Windows puts an old, small icon in the middle of a large empty frame: this keeps the middle half, where the
    /// icon is sharp. Every other icon stays as it is.
    pub(crate) fn without_frame(self) -> Self {
        let side = usize::try_from(self.width).unwrap_or(0);
        if side == 0 || self.width != self.height {
            return self;
        }
        let border = side / FRAME_SHARE;
        let middle = side / 4..side - side / 4;
        let (pixels, _) = self.pixels.as_chunks::<4>();
        let is_small = pixels.iter().enumerate().all(|(index, [.., alpha])| {
            let (x, y) = (index % side, index / side);
            let is_frame = x.min(y) < border || x.max(y) >= side - border;
            *alpha == 0 || is_frame || (middle.contains(&x) && middle.contains(&y))
        });
        if !is_small {
            return self;
        }
        let rows = pixels.chunks(side).skip(middle.start).take(middle.len());
        let kept = rows.flat_map(|row| row.iter().skip(middle.start).take(middle.len()));
        Self {
            width: self.width - 2 * (self.width / 4),
            height: self.height - 2 * (self.height / 4),
            pixels: kept.flatten().copied().collect(),
        }
    }
}

/// Copies a bitmap made by the shell.
pub(crate) fn from_bitmap(bitmap: HBITMAP) -> Result<Icon> {
    let mut description = BITMAP::default();
    let size = i32::try_from(size_of::<BITMAP>()).unwrap_or(0);
    let destination = (&raw mut description).cast::<c_void>();
    // SAFETY: `destination` has the size given to the call.
    if unsafe { GetObjectW(bitmap.into(), size, Some(destination)) } == 0 {
        return Err(Error::NoIcon);
    }
    let (width, height) = (description.bmWidth, description.bmHeight);
    let mut icon = Icon {
        width: width.unsigned_abs(),
        height: height.unsigned_abs(),
        pixels: vec![0; byte_count(width, height)],
    };
    let context = MemoryContext::create()?;
    let mut layout = top_down_layout(width, height);
    // SAFETY: the pixels hold every line of the layout, and the bitmap is not selected anywhere.
    let copied_lines = unsafe {
        GetDIBits(
            context.0,
            bitmap,
            0,
            icon.height,
            Some(icon.pixels.as_mut_ptr().cast::<c_void>()),
            &raw mut layout,
            DIB_RGB_COLORS,
        )
    };
    if copied_lines == 0 {
        return Err(last_error());
    }
    if is_transparent(&icon.pixels) {
        make_opaque(&mut icon.pixels);
    } else if has_straight_alpha(&icon.pixels) {
        premultiply(&mut icon.pixels);
    }
    Ok(icon)
}

/// Draws an icon at the requested size.
pub(crate) fn from_icon(icon: HICON, size: IconSize) -> Result<Icon> {
    let mut pixels = draw(icon, size, DI_NORMAL)?;
    if is_transparent(&pixels) {
        // Old icons have no alpha: a black pixel of their mask is opaque.
        let mask = draw(icon, size, DI_MASK)?;
        let (pixels, _) = pixels.as_chunks_mut::<BYTES_PER_PIXEL>();
        let (mask, _) = mask.as_chunks::<BYTES_PER_PIXEL>();
        for (pixel, covered) in pixels.iter_mut().zip(mask) {
            if covered[..ALPHA] == [0; ALPHA] {
                pixel[ALPHA] = OPAQUE;
            } else {
                pixel.fill(0);
            }
        }
    }
    Ok(Icon {
        width: size.0,
        height: size.0,
        pixels,
    })
}

fn draw(icon: HICON, size: IconSize, part: DI_FLAGS) -> Result<Vec<u8>> {
    let edge = i32::try_from(size.0).map_err(|_| Error::NoIcon)?;
    // The context is dropped first: Windows cannot delete a bitmap that is still selected.
    let context;
    let layout = top_down_layout(edge, edge);
    let mut start: *mut c_void = ptr::null_mut();
    // SAFETY: the layout is valid and `start` outlives the call.
    let bitmap = unsafe {
        CreateDIBSection(
            None,
            &raw const layout,
            DIB_RGB_COLORS,
            &raw mut start,
            None,
            0,
        )
    }?;
    // SAFETY: the bitmap was just created and nothing else owns it.
    let bitmap = unsafe { Owned::new(bitmap) };
    context = MemoryContext::create()?;
    // SAFETY: both objects are valid, and the bitmap is selected nowhere else.
    unsafe { SelectObject(context.0, (*bitmap).into()) };
    // SAFETY: the context is valid; a stale icon makes the call fail.
    unsafe { DrawIconEx(context.0, 0, 0, icon, edge, edge, 0, None, part) }?;
    // SAFETY: takes no argument; it ends the drawing before the pixels are read.
    let _flushed = unsafe { GdiFlush() };
    // SAFETY: Windows allocated the pixels of `layout` at `start`, and `bitmap` keeps them alive.
    Ok(unsafe { slice::from_raw_parts(start.cast::<u8>(), byte_count(edge, edge)) }.to_vec())
}

fn is_transparent(pixels: &[u8]) -> bool {
    let (pixels, _) = pixels.as_chunks::<BYTES_PER_PIXEL>();
    pixels.iter().all(|pixel| pixel[ALPHA] == 0)
}

fn make_opaque(pixels: &mut [u8]) {
    let (pixels, _) = pixels.as_chunks_mut::<BYTES_PER_PIXEL>();
    for pixel in pixels {
        pixel[ALPHA] = OPAQUE;
    }
}

/// The shell returns either kind without saying which. A colour above its alpha cannot be
/// premultiplied.
fn has_straight_alpha(pixels: &[u8]) -> bool {
    let (pixels, _) = pixels.as_chunks::<BYTES_PER_PIXEL>();
    pixels
        .iter()
        .any(|pixel| pixel[..ALPHA].iter().any(|colour| colour > &pixel[ALPHA]))
}

fn premultiply(pixels: &mut [u8]) {
    let (pixels, _) = pixels.as_chunks_mut::<BYTES_PER_PIXEL>();
    for pixel in pixels {
        let alpha = pixel[ALPHA];
        for colour in &mut pixel[..ALPHA] {
            *colour = scale(*colour, alpha);
        }
    }
}

/// `colour * alpha / 255`, rounded to the nearest.
fn scale(colour: u8, alpha: u8) -> u8 {
    let product = u16::from(colour) * u16::from(alpha);
    let rounded = (product + u16::from(OPAQUE) / 2) / u16::from(OPAQUE);
    u8::try_from(rounded).unwrap_or(OPAQUE)
}

fn byte_count(width: i32, height: i32) -> usize {
    usize::try_from(width).unwrap_or(0) * usize::try_from(height).unwrap_or(0) * BYTES_PER_PIXEL
}

/// A negative height asks Windows for the top line first.
fn top_down_layout(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: struct_size::<BITMAPINFOHEADER>(),
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: BITS_PER_PIXEL,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A drawing context without a screen.
struct MemoryContext(HDC);

impl MemoryContext {
    fn create() -> Result<Self> {
        // SAFETY: takes no pointer; the result is checked below.
        let context = unsafe { CreateCompatibleDC(None) };
        if context.is_invalid() {
            return Err(last_error());
        }
        Ok(Self(context))
    }
}

impl Drop for MemoryContext {
    fn drop(&mut self) {
        // SAFETY: the context is owned by this value and deleted only here.
        let _deleted = unsafe { DeleteDC(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{IDI_INFORMATION, LoadIconW};

    use super::*;

    #[test]
    fn premultiplied_colours_are_scaled_by_their_alpha() {
        let mut pixels = [255, 128, 0, 128, 10, 20, 30, 255, 9, 9, 9, 0];
        assert!(has_straight_alpha(&pixels));
        premultiply(&mut pixels);
        assert_eq!(pixels, [128, 64, 0, 128, 10, 20, 30, 255, 0, 0, 0, 0]);
        assert!(!has_straight_alpha(&pixels));
    }

    #[test]
    fn drawn_icon_is_premultiplied_and_partly_transparent() -> Result<()> {
        // SAFETY: the name is a static system resource, shared and never destroyed.
        let system_icon = unsafe { LoadIconW(None, IDI_INFORMATION) }?;
        let icon = from_icon(system_icon, IconSize(64))?;
        assert_eq!(icon.pixels.len(), 64 * 64 * BYTES_PER_PIXEL);
        let (pixels, _) = icon.pixels.as_chunks::<BYTES_PER_PIXEL>();
        assert!(pixels.iter().any(|pixel| pixel[ALPHA] == OPAQUE));
        assert!(pixels.iter().any(|pixel| pixel[ALPHA] == 0));
        assert!(
            pixels
                .iter()
                .all(|pixel| pixel[..ALPHA].iter().all(|colour| colour <= &pixel[ALPHA]))
        );
        Ok(())
    }

    fn square(is_drawn: impl Fn(u32, u32) -> bool) -> Icon {
        let places = (0..32).flat_map(|y| (0..32).map(move |x| (x, y)));
        let shade = |(x, y)| if is_drawn(x, y) { [OPAQUE; 4] } else { [0; 4] };
        Icon {
            width: 32,
            height: 32,
            pixels: places.flat_map(shade).collect(),
        }
    }

    #[test]
    fn a_small_icon_loses_its_frame() {
        let is_middle = |x: u32, y: u32| (8..24).contains(&x) && (8..24).contains(&y);
        let icon = square(|x, y| x == 1 || y == 30 || is_middle(x, y)).without_frame();
        assert_eq!((icon.width, icon.height), (16, 16));
        assert_eq!(icon.pixels, [OPAQUE; 16 * 16 * 4]);
    }

    #[test]
    fn an_icon_that_fills_its_place_stays_whole() {
        for icon in [square(|_, _| true), square(|x, _| x == 6)] {
            assert_eq!(icon.clone().without_frame(), icon);
        }
    }
}
