//! Resolves what to record into a capture item and the area of it that goes into the video.

use super::fail::Context;
use crate::{RecordError, Rect, Result, Target};
use windows::Graphics::Capture::GraphicsCaptureItem;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetCursorPos, GetForegroundWindow, GetShellWindow, IsWindow,
    WindowFromPoint,
};
use windows::core::{BOOL, factory};

pub(super) struct Source {
    pub item: GraphicsCaptureItem,
    /// Set when a window is recorded.
    pub window: Option<HWND>,
    /// Top-left corner of the captured item in virtual desktop pixels.
    pub origin: (i32, i32),
    /// The recorded part of the item, relative to its origin; `None` is all of it.
    pub crop: Option<Rect>,
    pub scale: f32,
}

pub(super) fn resolve(target: Target) -> Result<Source> {
    match target {
        Target::Monitor(id) => {
            let (monitor, area) = monitors()?
                .into_iter()
                .find(|(monitor, _)| monitor.0 as usize as u32 == id)
                .ok_or_else(|| RecordError::Unsupported("this monitor is not connected".into()))?;
            monitor_source(monitor, area, None)
        }
        Target::Region(region) => region_source(region),
        Target::CurrentMonitor => {
            // SAFETY: any point is accepted.
            let monitor = unsafe { MonitorFromPoint(pointer(), MONITOR_DEFAULTTOPRIMARY) };
            let (monitor, area) = with_area(monitor)
                .ok_or_else(|| RecordError::Backend("cannot find the current monitor".into()))?;
            monitor_source(monitor, area, None)
        }
        // SAFETY: no preconditions.
        Target::ActiveWindow => window_source(unsafe { GetForegroundWindow() }),
        Target::WindowUnderCursor => window_source(window_under_cursor()),
    }
}

fn region_source(region: Rect) -> Result<Source> {
    let (monitor, area) = monitors()?
        .into_iter()
        .find(|(_, area)| area.intersect(&region) == Some(region))
        .ok_or(RecordError::RegionSpansMonitors)?;
    let crop = Rect::new(region.x - area.x, region.y - area.y, region.w, region.h);
    monitor_source(monitor, area, Some(crop))
}

fn monitor_source(monitor: HMONITOR, area: Rect, crop: Option<Rect>) -> Result<Source> {
    let interop = interop()?;
    // SAFETY: `monitor` comes from the enumeration above.
    let item = unsafe { interop.CreateForMonitor(monitor) }.during("capture the monitor")?;
    Ok(Source {
        item,
        window: None,
        origin: (area.x, area.y),
        crop,
        scale: scale_of(monitor),
    })
}

/// The corner of the primary monitor when the system does not tell, as on the lock screen.
fn pointer() -> POINT {
    let mut at = POINT::default();
    // SAFETY: `at` is a valid out pointer.
    let _ = unsafe { GetCursorPos(&mut at) };
    at
}

fn window_under_cursor() -> HWND {
    // SAFETY: any point and any handle are accepted. The hit is a control inside the window.
    unsafe { GetAncestor(WindowFromPoint(pointer()), GA_ROOT) }
}

fn window_source(window: HWND) -> Result<Source> {
    // The desktop counts as a window that covers every monitor.
    // SAFETY: no preconditions.
    if window.is_invalid() || window == unsafe { GetShellWindow() } {
        return Err(RecordError::NoWindow);
    }
    let interop = interop()?;
    // SAFETY: a stale window handle makes the call fail.
    let item = unsafe { interop.CreateForWindow(window) }.during("capture the window")?;
    // SAFETY: any handle is accepted.
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    Ok(Source {
        item,
        window: Some(window),
        origin: window_origin(window).unwrap_or_default(),
        crop: None,
        scale: scale_of(monitor),
    })
}

/// The corner of the visible window frame, which is what a window capture starts at.
pub(super) fn window_origin(window: HWND) -> Option<(i32, i32)> {
    let mut bounds = RECT::default();
    // SAFETY: the attribute writes one RECT.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut bounds).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    Some((bounds.left, bounds.top))
}

pub(super) fn window_exists(window: HWND) -> bool {
    // SAFETY: any handle is accepted.
    unsafe { IsWindow(Some(window)) }.as_bool()
}

fn interop() -> Result<IGraphicsCaptureItemInterop> {
    factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().during("use screen capture")
}

fn scale_of(monitor: HMONITOR) -> f32 {
    let (mut x, mut y) = (96, 96);
    // SAFETY: both out values are valid. A failure leaves the default of 100 percent.
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    x as f32 / 96.0
}

fn monitors() -> Result<Vec<(HMONITOR, Rect)>> {
    let mut found: Vec<HMONITOR> = Vec::new();
    // SAFETY: `found` outlives the synchronous enumeration that fills it.
    let listed = unsafe {
        EnumDisplayMonitors(None, None, Some(collect), LPARAM((&raw mut found) as isize))
    };
    if !listed.as_bool() {
        return Err(RecordError::Backend("cannot list the monitors".into()));
    }
    Ok(found.into_iter().filter_map(with_area).collect())
}

fn with_area(monitor: HMONITOR) -> Option<(HMONITOR, Rect)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: `info` has its size set.
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then(|| {
            let r = info.rcMonitor;
            let area = Rect::new(
                r.left,
                r.top,
                (r.right - r.left) as u32,
                (r.bottom - r.top) as u32,
            );
            (monitor, area)
        })
}

unsafe extern "system" fn collect(
    monitor: HMONITOR,
    _dc: HDC,
    _area: *mut RECT,
    found: LPARAM,
) -> BOOL {
    // SAFETY: `found` is the vector passed to EnumDisplayMonitors.
    let found = unsafe { &mut *(found.0 as *mut Vec<HMONITOR>) };
    found.push(monitor);
    true.into()
}
