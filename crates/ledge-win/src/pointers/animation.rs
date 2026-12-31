//! Writes the frames of a pointer as an `.ani` file, the only form that Windows animates.

use super::image::{BYTES_PER_PIXEL, PointerImage, check, with_straight_alpha};
use crate::{Error, Result};

/// Windows counts the time of a frame in sixtieths of a second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameTime(pub u32);

/// The size of a `.cur` file with one image, before its image.
const DIRECTORY_BYTES: u32 = 22;
const CURSOR_TYPE: u16 = 2;
const BITMAP_HEADER_BYTES: u32 = 40;
const ANIMATION_HEADER_BYTES: u32 = 36;
/// The frames are whole `.cur` files, not bare pixels.
const FRAMES_ARE_FILES: u32 = 1;
/// Each line of the mask fills whole groups of 32 pixels, of 4 bytes each.
const MASK_GROUP_PIXELS: usize = 32;
const MASK_GROUP_BYTES: usize = 4;

/// # Errors
/// Fails without a frame, or when one is not a square of 256 pixels at most.
pub(super) fn animated_file(frames: &[PointerImage], time: FrameTime) -> Result<Vec<u8>> {
    if frames.is_empty() {
        return Err(Error::PointerImage);
    }
    let mut list = b"fram".to_vec();
    for frame in frames {
        list.extend(chunk(*b"icon", &cursor_file(frame)?)?);
    }
    let count = to_u32(frames.len())?;
    let header = numbers(&[
        ANIMATION_HEADER_BYTES,
        count,
        count,
        // The size, the depth and the planes are those of the frames.
        0,
        0,
        0,
        0,
        time.0,
        FRAMES_ARE_FILES,
    ]);
    let mut body = b"ACON".to_vec();
    body.extend(chunk(*b"anih", &header)?);
    body.extend(chunk(*b"LIST", &list)?);
    chunk(*b"RIFF", &body)
}

/// Every content written here has an even size, so none needs the padding of the format.
fn chunk(name: [u8; 4], content: &[u8]) -> Result<Vec<u8>> {
    let size = to_u32(content.len())?.to_le_bytes();
    Ok([&name[..], &size, content].concat())
}

fn cursor_file(image: &PointerImage) -> Result<Vec<u8>> {
    check(image)?;
    // The format writes 256 as zero.
    let edge = match image.width {
        256 => 0,
        edge => u8::try_from(edge).map_err(|_| Error::PointerImage)?,
    };
    if image.width != image.height {
        return Err(Error::PointerImage);
    }
    let bitmap = bitmap(image)?;
    let mut file = Vec::new();
    for number in [0, CURSOR_TYPE, 1] {
        file.extend(number.to_le_bytes());
    }
    file.extend([edge, edge, 0, 0]);
    for position in [image.hotspot.x, image.hotspot.y] {
        let position = u16::try_from(position).map_err(|_| Error::PointerImage)?;
        file.extend(position.to_le_bytes());
    }
    file.extend(numbers(&[to_u32(bitmap.len())?, DIRECTORY_BYTES]));
    file.extend(bitmap);
    Ok(file)
}

/// The header, the lines of colours from the bottom up, then an empty mask.
fn bitmap(image: &PointerImage) -> Result<Vec<u8>> {
    let side = usize::try_from(image.width).map_err(|_| Error::PointerImage)?;
    let mut bitmap = numbers(&[
        BITMAP_HEADER_BYTES,
        image.width,
        // The mask counts as a second image below the first.
        image.height * 2,
        // One plane of 32 bits per pixel.
        1 | 32 << 16,
        0,
        0,
        0,
        0,
        0,
        0,
    ]);
    let pixels = with_straight_alpha(&image.pixels);
    for line in pixels.rchunks_exact(side * BYTES_PER_PIXEL) {
        bitmap.extend(line);
    }
    let mask = side.div_ceil(MASK_GROUP_PIXELS) * MASK_GROUP_BYTES * side;
    bitmap.resize(bitmap.len() + mask, 0);
    Ok(bitmap)
}

fn numbers(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn to_u32(size: usize) -> Result<u32> {
    u32::try_from(size).map_err(|_| Error::PointerImage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pointers::Hotspot;

    fn frame() -> PointerImage {
        PointerImage {
            width: 2,
            height: 2,
            hotspot: Hotspot { x: 1, y: 0 },
            pixels: [
                [1, 1, 1, 255],
                [2, 2, 2, 255],
                [3, 3, 3, 255],
                [4, 4, 4, 255],
            ]
            .concat(),
        }
    }

    #[test]
    fn a_frame_is_a_cursor_file_written_from_the_bottom_up() -> Result<()> {
        let file = cursor_file(&frame())?;
        assert_eq!(file[..14], [0, 0, 2, 0, 1, 0, 2, 2, 0, 0, 1, 0, 0, 0]);
        // The header of the bitmap, then 16 bytes of colours and 8 of mask.
        assert_eq!(file.len(), 22 + 40 + 16 + 8);
        assert_eq!(file[62], 3);
        assert_eq!(file[70], 1);
        Ok(())
    }

    #[test]
    fn every_size_of_the_file_is_the_real_one() -> Result<()> {
        let file = animated_file(&[frame(), frame()], FrameTime(2))?;
        let size_at = |place: usize| -> Option<u32> {
            let bytes = file.get(place..place + 4)?.try_into().ok()?;
            Some(u32::from_le_bytes(bytes))
        };
        assert_eq!(size_at(4), Some(to_u32(file.len() - 8)?));
        // `RIFF`, its size, `ACON`, `anih`, its size and its 36 bytes, then `LIST`.
        assert_eq!(&file[56..60], b"LIST");
        assert_eq!(size_at(60), Some(to_u32(file.len() - 64)?));
        Ok(())
    }

    #[test]
    fn frames_that_no_file_can_hold_are_refused() {
        assert!(animated_file(&[], FrameTime(2)).is_err());
        let flat = PointerImage {
            height: 1,
            pixels: vec![0; 8],
            ..frame()
        };
        assert!(cursor_file(&flat).is_err());
    }
}
