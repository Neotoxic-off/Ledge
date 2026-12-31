//! Decodes pictures that come from other programs, such as the cover of an album.

use std::{fs::File, io::Read, path::Path};

use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand, WICRect,
};

use crate::{Error, Result, apps::Icon, interop::create_object};

/// A small file can announce a huge picture: it is refused before it is decoded.
const MAX_EDGE: u32 = 8192;
const MAX_ENCODED_BYTES: usize = 32 * 1024 * 1024;
const BYTES_PER_PIXEL: u32 = 4;

/// Like [`decode_square`], for a file.
///
/// # Errors
/// Fails when the file cannot be read, too.
pub fn read_square(path: &Path, edge: u32) -> Result<Icon> {
    let mut encoded = Vec::new();
    // One byte more than allowed is enough to refuse the file.
    let limit = MAX_ENCODED_BYTES as u64 + 1;
    let read = File::open(path).and_then(|file| file.take(limit).read_to_end(&mut encoded));
    read.map_err(windows::core::Error::from)?;
    decode_square(&encoded, edge)
}

/// The centre of a PNG, JPEG or other picture, as a square of `edge` pixels.
///
/// # Errors
/// Fails when the picture is damaged or too large.
pub fn decode_square(encoded: &[u8], edge: u32) -> Result<Icon> {
    if encoded.len() > MAX_ENCODED_BYTES {
        return Err(Error::PictureTooLarge);
    }
    let factory: IWICImagingFactory = create_object(&CLSID_WICImagingFactory)?;
    // SAFETY: the factory is live.
    let stream = unsafe { factory.CreateStream() }?;
    // SAFETY: `encoded` outlives the stream, which is dropped when this function returns.
    unsafe { stream.InitializeFromMemory(encoded) }?;
    // SAFETY: the stream is initialised; a null vendor accepts every decoder.
    let decoder = unsafe {
        factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
    }?;
    // SAFETY: the decoder is live.
    let frame = unsafe { decoder.GetFrame(0) }?;
    let square = centre_square(&frame)?;
    // SAFETY: the factory is live.
    let clipper = unsafe { factory.CreateBitmapClipper() }?;
    // SAFETY: `square` lies inside the frame and outlives the call.
    unsafe { clipper.Initialize(&frame, &raw const square) }?;
    // SAFETY: the factory is live.
    let scaler = unsafe { factory.CreateBitmapScaler() }?;
    // SAFETY: the clipper is initialised.
    unsafe { scaler.Initialize(&clipper, edge, edge, WICBitmapInterpolationModeFant) }?;
    copy_pixels(&factory, &scaler, edge)
}

fn centre_square(frame: &IWICBitmapSource) -> Result<WICRect> {
    let (mut width, mut height) = (0, 0);
    // SAFETY: both numbers outlive the call, which only writes to them.
    unsafe { frame.GetSize(&raw mut width, &raw mut height) }?;
    if width.max(height) > MAX_EDGE {
        return Err(Error::PictureTooLarge);
    }
    let edge = width.min(height);
    let signed = |value: u32| i32::try_from(value).map_err(|_| Error::PictureTooLarge);
    Ok(WICRect {
        X: signed((width - edge) / 2)?,
        Y: signed((height - edge) / 2)?,
        Width: signed(edge)?,
        Height: signed(edge)?,
    })
}

fn copy_pixels(factory: &IWICImagingFactory, source: &IWICBitmapSource, edge: u32) -> Result<Icon> {
    // SAFETY: the factory is live.
    let converter = unsafe { factory.CreateFormatConverter() }?;
    let format = GUID_WICPixelFormat32bppPBGRA;
    // SAFETY: the source is initialised, `format` outlives the call and no palette is needed.
    unsafe {
        converter.Initialize(
            source,
            &raw const format,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
    }?;
    let row = edge * BYTES_PER_PIXEL;
    let mut pixels = vec![0; (row * edge) as usize];
    // SAFETY: a null rectangle means the whole picture, and the buffer holds `edge` rows.
    unsafe { converter.CopyPixels(std::ptr::null(), row, &mut pixels) }?;
    Ok(Icon {
        width: edge,
        height: edge,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 24-bit bitmap of 2 by 1: a blue pixel, then a red one, and two bytes to fill the row.
    fn two_pixels() -> Vec<u8> {
        let mut file = b"BM".to_vec();
        for number in [62_u32, 0, 54, 40, 2, 1] {
            file.extend(number.to_le_bytes());
        }
        file.extend([1, 0, 24, 0]);
        file.extend([0; 24]);
        file.extend([255, 0, 0, 0, 0, 255, 0, 0]);
        file
    }

    #[test]
    fn a_wide_picture_gives_a_square_with_opaque_pixels() -> Result<()> {
        let icon = decode_square(&two_pixels(), 4)?;
        assert_eq!((icon.width, icon.height, icon.pixels.len()), (4, 4, 64));
        assert!(
            icon.pixels
                .iter()
                .skip(3)
                .step_by(4)
                .all(|&alpha| alpha == 255)
        );
        Ok(())
    }

    #[test]
    fn bytes_that_are_not_a_picture_are_refused() {
        assert!(decode_square(b"not a picture", 4).is_err());
        assert!(decode_square(&[], 4).is_err());
    }

    #[test]
    fn a_huge_picture_is_refused() {
        let mut file = two_pixels();
        file[18..22].copy_from_slice(&100_000_u32.to_le_bytes());
        assert!(decode_square(&file, 4).is_err());
    }
}
