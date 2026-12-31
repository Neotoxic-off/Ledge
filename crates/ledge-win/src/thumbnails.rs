//! Live pictures of other windows, drawn by Windows itself.

use windows::Win32::{
    Foundation::RECT,
    Graphics::Dwm::{
        DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE,
        DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
        DwmUpdateThumbnailProperties,
    },
};

use crate::{
    Result,
    canvas::{Rect, to_f32, whole_pixels},
    surface::Surface,
    windows_list::WindowId,
};

/// How strongly a picture covers what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThumbnailOpacity(pub u8);

impl ThumbnailOpacity {
    pub const FULL: Self = Self(u8::MAX);
}

/// The size of a window, in real pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceSize {
    pub width: i32,
    pub height: i32,
}

/// A live picture of a window on a surface, until it is dropped. The surface must leave its place
/// transparent: Windows does not promise which of the two is in front.
#[must_use = "the picture disappears once this is dropped"]
pub struct Thumbnail(isize);

impl Thumbnail {
    /// Prepares the picture of `source`, still hidden. The last one prepared is in front.
    ///
    /// # Errors
    /// Fails when the window is gone.
    pub fn new(surface: &Surface, source: WindowId) -> Result<Self> {
        let destination = surface.window_id().handle();
        // SAFETY: the destination belongs to this process; a stale source makes the call fail.
        Ok(Self(unsafe {
            DwmRegisterThumbnail(destination, source.handle())
        }?))
    }

    /// The size of the window. A minimised window gives the size of its last picture.
    ///
    /// # Errors
    /// Fails when the window is gone.
    pub fn source_size(&self) -> Result<SourceSize> {
        // SAFETY: the thumbnail is registered until it is dropped.
        let size = unsafe { DwmQueryThumbnailSourceSize(self.0) }?;
        Ok(SourceSize {
            width: size.cx,
            height: size.cy,
        })
    }

    /// The largest centred part of `area` with the shape of the window.
    ///
    /// # Errors
    /// Fails when the window is gone.
    pub fn place_in(&self, area: Rect) -> Result<Rect> {
        Ok(fit(self.source_size()?, area))
    }

    /// Shows the picture in `area`, in the units of a view.
    ///
    /// # Errors
    /// Fails when the window is gone.
    pub fn show(&self, area: Rect, scale: f32, opacity: ThumbnailOpacity) -> Result<()> {
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE,
            rcDestination: to_pixels(area, scale),
            opacity: opacity.0,
            fVisible: true.into(),
            ..Default::default()
        };
        // SAFETY: the thumbnail is registered and `properties` outlives the call.
        unsafe { DwmUpdateThumbnailProperties(self.0, &raw const properties) }?;
        Ok(())
    }
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        // Windows already forgot it when one of the two windows is gone.
        // SAFETY: registered by this value and released only here.
        let _released = unsafe { DwmUnregisterThumbnail(self.0) };
    }
}

fn fit(source: SourceSize, area: Rect) -> Rect {
    let side = |length: i32| to_f32(length.max(1));
    let (width, height) = (side(source.width), side(source.height));
    let ratio = (area.width / width).min(area.height / height);
    let (width, height) = (width * ratio, height * ratio);
    Rect::new(
        area.x + (area.width - width) / 2.0,
        area.y + (area.height - height) / 2.0,
        width,
        height,
    )
}

fn to_pixels(area: Rect, scale: f32) -> RECT {
    let pixels = |value: f32| i32::try_from(whole_pixels(value * scale)).unwrap_or(i32::MAX);
    RECT {
        left: pixels(area.x),
        top: pixels(area.y),
        right: pixels(area.right()),
        bottom: pixels(area.bottom()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_keeps_the_shape_of_the_window_and_is_centred() {
        let area = Rect::new(10.0, 20.0, 200.0, 100.0);
        let fitted = |width, height| to_pixels(fit(SourceSize { width, height }, area), 1.0);
        let edges = |place: RECT| (place.left, place.top, place.right, place.bottom);
        assert_eq!(edges(fitted(1600, 400)), (10, 45, 210, 95));
        assert_eq!(edges(fitted(500, 1000)), (85, 20, 135, 120));
        assert_eq!(edges(fitted(0, 0)), (60, 20, 160, 120));
    }

    #[test]
    fn the_place_follows_the_scale() {
        let place = to_pixels(Rect::new(10.0, 20.0, 100.0, 50.0), 1.5);
        let expected = RECT {
            left: 15,
            top: 30,
            right: 165,
            bottom: 105,
        };
        assert_eq!(place, expected);
    }
}
