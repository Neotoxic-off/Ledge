//! Turns plain pixels into a pointer.

use std::ffi::c_void;

use windows::{
    Win32::{
        Graphics::Gdi::{CreateBitmap, HBITMAP},
        UI::WindowsAndMessaging::{CreateIconIndirect, HCURSOR, ICONINFO},
    },
    core::Owned,
};

use crate::{Error, Result, interop::last_error};

pub(super) const BYTES_PER_PIXEL: usize = 4;
const ALPHA: usize = 3;
const COLOUR_BITS: u32 = 32;
const MASK_BITS: u32 = 1;
/// Each line of a mask fills whole groups of 16 pixels, of 2 bytes each.
const MASK_GROUP_PIXELS: usize = 16;
const MASK_GROUP_BYTES: usize = 2;
/// Larger than any pointer Windows shows.
const MAX_EDGE: u32 = 512;

/// The pixel of a pointer that clicks, from the top left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotspot {
    pub x: u32,
    pub y: u32,
}

/// An image of 4 bytes per pixel, from the top left: blue, green, red (premultiplied) and alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointerImage {
    pub width: u32,
    pub height: u32,
    pub hotspot: Hotspot,
    pub pixels: Vec<u8>,
}

pub(super) fn create_cursor(image: &PointerImage) -> Result<Owned<HCURSOR>> {
    check(image)?;
    let colour = create_bitmap(image, COLOUR_BITS, &with_straight_alpha(&image.pixels))?;
    // The alpha decides alone: the mask, still required, is empty.
    let mask = create_bitmap(image, MASK_BITS, &vec![0; mask_size(image)])?;
    let description = ICONINFO {
        fIcon: false.into(),
        xHotspot: image.hotspot.x,
        yHotspot: image.hotspot.y,
        hbmMask: *mask,
        hbmColor: *colour,
    };
    // SAFETY: both bitmaps are valid during the call, which copies them.
    let icon = unsafe { CreateIconIndirect(&raw const description) }?;
    // SAFETY: the pointer was just created and nothing else owns it.
    Ok(unsafe { Owned::new(HCURSOR(icon.0)) })
}

pub(super) fn check(image: &PointerImage) -> Result<()> {
    let edges = [image.width, image.height];
    let is_valid = edges.iter().all(|edge| (1..=MAX_EDGE).contains(edge))
        && image.hotspot.x < image.width
        && image.hotspot.y < image.height
        && image.pixels.len() == pixel_count(image) * BYTES_PER_PIXEL;
    is_valid.then_some(()).ok_or(Error::PointerImage)
}

fn pixel_count(image: &PointerImage) -> usize {
    to_usize(image.width) * to_usize(image.height)
}

fn mask_size(image: &PointerImage) -> usize {
    to_usize(image.width).div_ceil(MASK_GROUP_PIXELS) * MASK_GROUP_BYTES * to_usize(image.height)
}

fn to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// `bits` holds every line of a bitmap with this size and depth.
fn create_bitmap(image: &PointerImage, depth: u32, bits: &[u8]) -> Result<Owned<HBITMAP>> {
    let (width, height) = (image.width.cast_signed(), image.height.cast_signed());
    let start = bits.as_ptr().cast::<c_void>();
    // SAFETY: `check` limits the size, for which the callers allocate every line.
    let bitmap = unsafe { CreateBitmap(width, height, 1, depth, Some(start)) };
    if bitmap.is_invalid() {
        return Err(last_error());
    }
    // SAFETY: the bitmap was just created and nothing else owns it.
    Ok(unsafe { Owned::new(bitmap) })
}

/// Windows stores the colours of a pointer without their alpha.
pub(super) fn with_straight_alpha(pixels: &[u8]) -> Vec<u8> {
    let mut straight = pixels.to_vec();
    for pixel in straight.as_chunks_mut::<BYTES_PER_PIXEL>().0 {
        let alpha = pixel[ALPHA];
        for colour in &mut pixel[..ALPHA] {
            *colour = unscale(*colour, alpha);
        }
    }
    straight
}

/// `colour * 255 / alpha`, rounded to the nearest.
fn unscale(colour: u8, alpha: u8) -> u8 {
    let (colour, alpha) = (u32::from(colour), u32::from(alpha));
    (colour * u32::from(u8::MAX) + alpha / 2)
        .checked_div(alpha)
        .map_or(0, |value| u8::try_from(value).unwrap_or(u8::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, height: u32, bytes: usize) -> PointerImage {
        PointerImage {
            width,
            height,
            hotspot: Hotspot { x: 0, y: 0 },
            pixels: vec![0; bytes],
        }
    }

    #[test]
    fn alpha_is_taken_out_of_the_colours() {
        let straight = with_straight_alpha(&[64, 128, 0, 128, 9, 9, 9, 0, 1, 2, 3, 255]);
        assert_eq!(straight, [128, 255, 0, 128, 0, 0, 0, 0, 1, 2, 3, 255]);
    }

    #[test]
    fn only_consistent_images_are_accepted() {
        assert!(check(&image(2, 3, 24)).is_ok());
        let outside = PointerImage {
            hotspot: Hotspot { x: 2, y: 0 },
            ..image(2, 3, 24)
        };
        for wrong in [
            image(2, 3, 23),
            image(0, 3, 0),
            image(513, 1, 2052),
            outside,
        ] {
            assert!(matches!(check(&wrong), Err(Error::PointerImage)));
        }
    }
}
