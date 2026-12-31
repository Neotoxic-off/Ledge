//! The drawing devices: Direct2D on a CPU (WARP) device, which keeps memory low.

use windows::{
    Win32::{
        Foundation::{D2DERR_RECREATE_TARGET, HMODULE},
        Graphics::{
            Direct2D::{
                Common::{D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT},
                D2D1_BITMAP_OPTIONS, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ,
                D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
                D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_MAP_OPTIONS_READ, D2D1CreateDevice,
                ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext,
            },
            Direct3D::D3D_DRIVER_TYPE_WARP,
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
                ID3D11Device,
            },
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice},
        },
    },
    core::Interface,
};

use super::{
    Canvas,
    text::{TextEngine, TextSize, TextStyle},
};
use crate::Result;

pub(super) const BASE_DPI: f32 = 96.0;
const BYTES_PER_PIXEL: u32 = 4;

/// Premultiplied BGRA pixels ready to draw.
#[derive(Clone)]
pub struct Image(pub(super) ID2D1Bitmap1);

/// The drawing devices, shared by every surface of the UI thread.
pub struct Painter {
    pub(crate) d2d: ID2D1Device,
    resources: ID2D1DeviceContext,
    pub(super) text: TextEngine,
}

impl Painter {
    /// # Errors
    /// Fails when Direct3D, Direct2D or DirectWrite cannot start.
    pub fn new() -> Result<Self> {
        let mut device: Option<ID3D11Device> = None;
        // SAFETY: `device` outlives the call, which only writes to it.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&raw mut device),
                None,
                None,
            )
        }?;
        let dxgi: IDXGIDevice = device
            .ok_or_else(|| windows::core::Error::from(D2DERR_RECREATE_TARGET))?
            .cast()?;
        // SAFETY: `dxgi` is a live device created with BGRA support, as Direct2D requires.
        let d2d = unsafe { D2D1CreateDevice(&dxgi, None) }?;
        // SAFETY: `d2d` is a live device.
        let resources = unsafe { d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }?;
        Ok(Self {
            d2d,
            resources,
            text: TextEngine::new()?,
        })
    }

    /// Uploads premultiplied BGRA pixels, `width * height * 4` bytes.
    ///
    /// # Errors
    /// Fails when the size does not match the pixels.
    pub fn image(&self, pixels: &[u8], width: u32, height: u32) -> Result<Image> {
        let expected = u64::from(width) * u64::from(height) * u64::from(BYTES_PER_PIXEL);
        if width == 0 || pixels.len() as u64 != expected {
            return Err(crate::Error::ImageSize);
        }
        let properties = bitmap_properties(1.0, D2D1_BITMAP_OPTIONS_NONE);
        // SAFETY: `pixels` holds exactly `height` rows of `width * 4` bytes, checked above.
        let bitmap = unsafe {
            self.resources.CreateBitmap(
                D2D_SIZE_U { width, height },
                Some(pixels.as_ptr().cast()),
                width * BYTES_PER_PIXEL,
                &raw const properties,
            )
        }?;
        Ok(Image(bitmap))
    }

    /// Width and height of `text` when limited to `max_width`.
    ///
    /// # Errors
    /// Fails when the font cannot be loaded.
    pub fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> Result<TextSize> {
        self.text.measure(text, style, max_width)
    }

    /// Draws into memory and returns premultiplied BGRA rows, for tests and previews.
    ///
    /// # Errors
    /// Fails when the bitmap is too large or the drawing fails.
    pub fn render(
        &self,
        width: u32,
        height: u32,
        scale: f32,
        draw: impl FnOnce(&Canvas) -> Result<()>,
    ) -> Result<Vec<u8>> {
        // SAFETY: `self.d2d` is a live device.
        let context = unsafe {
            self.d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
        }?;
        let size = D2D_SIZE_U { width, height };
        let target = blank_bitmap(&context, size, scale, D2D1_BITMAP_OPTIONS_TARGET)?;
        // SAFETY: `target` was created with the TARGET option by this context.
        unsafe { context.SetTarget(&target) };
        // SAFETY: the context has a target and is not drawing yet.
        unsafe { context.BeginDraw() };
        let drawn =
            Canvas::new(self, context.clone(), scale, (0, 0)).and_then(|canvas| draw(&canvas));
        // SAFETY: matches the BeginDraw above, whatever the drawing returned.
        unsafe { context.EndDraw(None, None) }?;
        drawn?;
        let readback = blank_bitmap(&context, size, scale, D2D1_BITMAP_OPTIONS_CPU_READ)?;
        // SAFETY: both bitmaps have the same size and format.
        unsafe { readback.CopyFromBitmap(None, &target, None) }?;
        read_pixels(&readback, size)
    }

    /// Gives back the memory cached by the drawing devices. Call it when a panel closes.
    pub fn trim(&self) {
        self.text.forget_formats();
        // SAFETY: `d2d` is live and no drawing is in progress on this thread.
        unsafe { self.d2d.ClearResources(0) };
    }
}

/// A bitmap that can be drawn on or read, but not drawn elsewhere.
fn blank_bitmap(
    context: &ID2D1DeviceContext,
    size: D2D_SIZE_U,
    scale: f32,
    usage: D2D1_BITMAP_OPTIONS,
) -> Result<ID2D1Bitmap1> {
    let properties = bitmap_properties(scale, usage | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
    // SAFETY: no source pixels are passed, so the pitch is ignored.
    Ok(unsafe { context.CreateBitmap(size, None, 0, &raw const properties) }?)
}

/// Copies the rows of a bitmap created with the `CPU_READ` option.
fn read_pixels(bitmap: &ID2D1Bitmap1, size: D2D_SIZE_U) -> Result<Vec<u8>> {
    // SAFETY: the caller created `bitmap` with the CPU_READ option.
    let mapped = unsafe { bitmap.Map(D2D1_MAP_OPTIONS_READ) }?;
    let row = (size.width * BYTES_PER_PIXEL) as usize;
    let mut pixels = Vec::with_capacity(row * size.height as usize);
    for index in 0..size.height as usize {
        // SAFETY: `index` is below the height, so the row lies inside the mapped memory.
        let start = unsafe { mapped.bits.add(index * mapped.pitch as usize) };
        // SAFETY: each mapped row holds at least `row` bytes until Unmap.
        pixels.extend_from_slice(unsafe { std::slice::from_raw_parts(start, row) });
    }
    // SAFETY: `bitmap` is mapped and no slice into it remains.
    unsafe { bitmap.Unmap() }?;
    Ok(pixels)
}

fn bitmap_properties(scale: f32, options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: BASE_DPI * scale,
        dpiY: BASE_DPI * scale,
        bitmapOptions: options,
        ..Default::default()
    }
}
