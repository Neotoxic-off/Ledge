//! The sizes and places that the switcher starts from.

use ledge_core::geometry;
use ledge_win::{
    canvas::Rect,
    surface::Bounds,
    thumbnails::Thumbnail,
    windows_list::{self, WindowInfo, WindowState},
};

use crate::{
    features::{
        placement::{Display, to_rect},
        switcher::layout::Extent,
    },
    ui::to_dip,
};

/// The shape of a window that Windows cannot picture.
const USUAL_RATIO: f32 = 1.6;
/// Every layout fits a screen of this size.
const NEEDED: Extent = Extent {
    width: 1280.0,
    height: 660.0,
};

/// How much larger than usual a layout still fits the screen.
pub fn room_on(display: &Display) -> f32 {
    let area = display.screen.work_area;
    let across = to_dip(area.width, display.scale) / NEEDED.width;
    across.min(to_dip(area.height, display.scale) / NEEDED.height)
}

/// Width for one unit of height.
pub fn ratio_of(picture: Option<&Thumbnail>) -> f32 {
    let size = picture.and_then(|one| one.source_size().ok());
    match size {
        Some(size) if size.width > 0 && size.height > 0 => {
            to_dip(size.width, 1.0) / to_dip(size.height, 1.0)
        }
        _ => USUAL_RATIO,
    }
}

/// Where the window is, or where it returns.
pub fn place_of(window: &WindowInfo) -> Rect {
    let bounds = match window.state {
        WindowState::Minimised => windows_list::normal_bounds(window.id),
        _ => windows_list::visible_bounds(window.id),
    };
    bounds.map_or(Rect::new(0.0, 0.0, 0.0, 0.0), |bounds| {
        to_view(to_rect(bounds))
    })
}

pub fn to_view(rect: geometry::Rect) -> Rect {
    let length = |pixels| to_dip(pixels, 1.0);
    Rect::new(
        length(rect.x),
        length(rect.y),
        length(rect.width),
        length(rect.height),
    )
}

/// Where the window waits until its size is known.
pub const fn corner_of(area: geometry::Rect) -> Bounds {
    Bounds {
        x: area.x,
        y: area.y,
        width: 1,
        height: 1,
    }
}
