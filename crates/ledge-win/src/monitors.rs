//! The screens connected to this PC.

use windows::{
    Win32::{
        Foundation::{LPARAM, RECT},
        Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::MONITORINFOF_PRIMARY,
        },
    },
    core::BOOL,
};

use crate::{Result, canvas::to_f32, surface::Bounds};

const BASE_DPI: f32 = 96.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorRole {
    Primary,
    Secondary,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    /// The device name given by Windows, such as `\\.\DISPLAY1`.
    pub name: String,
    pub role: MonitorRole,
    pub bounds: Bounds,
    /// Real pixels per device-independent pixel.
    pub scale: f32,
}

/// A screen with the part of it that windows can use: the bars are left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    pub monitor: Monitor,
    pub area: Bounds,
}

/// Every connected screen, the primary one first.
///
/// # Errors
/// Fails when Windows cannot list the screens or describe one of them.
pub fn list() -> Result<Vec<Monitor>> {
    let workspaces = workspaces()?;
    Ok(workspaces.into_iter().map(|space| space.monitor).collect())
}

/// The space for windows on every connected screen, the primary one first.
///
/// # Errors
/// Fails when Windows cannot list the screens or describe one of them.
pub fn workspaces() -> Result<Vec<Workspace>> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    let destination = LPARAM((&raw mut handles) as isize);
    // SAFETY: `collect` receives `handles`, which outlives this synchronous call.
    unsafe { EnumDisplayMonitors(None, None, Some(collect), destination) }.ok()?;
    let mut workspaces = handles
        .into_iter()
        .map(describe)
        .collect::<Result<Vec<_>>>()?;
    workspaces.sort_by_key(|space| space.monitor.role != MonitorRole::Primary);
    Ok(workspaces)
}

extern "system" fn collect(
    monitor: HMONITOR,
    _context: HDC,
    _area: *mut RECT,
    destination: LPARAM,
) -> BOOL {
    let handles = destination.0 as *mut Vec<HMONITOR>;
    // SAFETY: `list` passed a pointer to its own vector, which nothing else uses meanwhile.
    unsafe { &mut *handles }.push(monitor);
    true.into()
}

fn describe(monitor: HMONITOR) -> Result<Workspace> {
    let mut details = MONITORINFOEXW::default();
    details.monitorInfo.cbSize = u32::try_from(size_of::<MONITORINFOEXW>()).unwrap_or(0);
    let destination = (&raw mut details).cast::<MONITORINFO>();
    // SAFETY: cbSize announces the extended structure, which `destination` points to.
    unsafe { GetMonitorInfoW(monitor, destination) }.ok()?;
    let is_primary = details.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
    let described = Monitor {
        name: text_until_null(&details.szDevice),
        role: if is_primary {
            MonitorRole::Primary
        } else {
            MonitorRole::Secondary
        },
        bounds: bounds(details.monitorInfo.rcMonitor),
        scale: scale(monitor)?,
    };
    Ok(Workspace {
        monitor: described,
        area: bounds(details.monitorInfo.rcWork),
    })
}

fn scale(monitor: HMONITOR) -> Result<f32> {
    let (mut horizontal, mut vertical) = (0_u32, 0_u32);
    // SAFETY: both values outlive the call, which only writes to them.
    unsafe {
        GetDpiForMonitor(
            monitor,
            MDT_EFFECTIVE_DPI,
            &raw mut horizontal,
            &raw mut vertical,
        )
    }?;
    Ok(i32::try_from(horizontal).map_or(1.0, |dpi| to_f32(dpi) / BASE_DPI))
}

fn bounds(area: RECT) -> Bounds {
    Bounds {
        x: area.left,
        y: area.top,
        width: u32::try_from(area.right - area.left).unwrap_or(0),
        height: u32::try_from(area.bottom - area.top).unwrap_or(0),
    }
}

fn text_until_null(characters: &[u16]) -> String {
    let length = characters
        .iter()
        .position(|&character| character == 0)
        .unwrap_or(characters.len());
    String::from_utf16_lossy(&characters[..length])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_starts_with_the_only_primary_screen() -> Result<()> {
        let monitors = list()?;
        let roles: Vec<MonitorRole> = monitors.iter().map(|monitor| monitor.role).collect();
        assert_eq!(roles.first(), Some(&MonitorRole::Primary));
        assert!(!roles[1..].contains(&MonitorRole::Primary));
        Ok(())
    }

    #[test]
    fn windows_fit_inside_their_screen() -> Result<()> {
        for space in workspaces()? {
            assert!(space.area.width <= space.monitor.bounds.width);
            assert!(space.area.height <= space.monitor.bounds.height);
        }
        Ok(())
    }

    #[test]
    fn text_stops_at_the_first_null() {
        assert_eq!(text_until_null(&[65, 66, 0, 67]), "AB");
        assert_eq!(text_until_null(&[65]), "A");
    }
}
