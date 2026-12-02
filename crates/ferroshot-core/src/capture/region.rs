//! Pure geometry shared by every backend: which area a mode means, and cutting it out of a desktop shot.

use super::screen::WindowInfo;
use super::{Capture, CaptureError, CaptureMode};
use crate::geometry::{Monitor, Point, Rect};
use image::imageops;

pub fn desktop_rect(monitors: &[Monitor]) -> Rect {
    monitors
        .iter()
        .fold(Rect::default(), |all, m| all.union(&m.rect))
}

/// The monitor under the pointer, else the primary one, else the first.
pub fn current_monitor(
    monitors: &[Monitor],
    pointer: Option<Point>,
) -> Result<&Monitor, CaptureError> {
    pointer
        .and_then(|p| monitors.iter().find(|m| m.rect.contains(p)))
        .or_else(|| monitors.iter().find(|m| m.primary))
        .or(monitors.first())
        .ok_or(CaptureError::NoSuchMonitor(0))
}

/// Grows a client rectangle by window manager frame extents given as left, right, top, bottom.
pub fn frame_from_extents(content: Rect, [left, right, top, bottom]: [u32; 4]) -> Rect {
    Rect::new(
        content.x - left as i32,
        content.y - top as i32,
        content.w + left + right,
        content.h + top + bottom,
    )
}

fn picked_window<'a>(
    windows: &'a [WindowInfo],
    mode: &CaptureMode,
    pointer: Option<Point>,
) -> Option<&'a WindowInfo> {
    match mode {
        CaptureMode::ActiveWindow => windows.iter().find(|w| w.active),
        CaptureMode::WindowUnderCursor => {
            pointer.and_then(|p| windows.iter().find(|w| w.frame.contains(p)))
        }
        _ => None,
    }
}

/// The title of the window a window mode captures.
pub fn target_title(
    mode: &CaptureMode,
    pointer: Option<Point>,
    windows: &[WindowInfo],
) -> Option<String> {
    picked_window(windows, mode, pointer)?.title.clone()
}

fn window_area(
    windows: &[WindowInfo],
    mode: &CaptureMode,
    pointer: Option<Point>,
    decorations: bool,
    desktop: Rect,
) -> Result<Rect, CaptureError> {
    let window = picked_window(windows, mode, pointer).ok_or(CaptureError::NoWindow)?;
    let rect = if decorations {
        window.frame
    } else {
        window.content
    };
    rect.intersect(&desktop).ok_or(CaptureError::NoWindow)
}

/// The desktop area `mode` asks for. `windows` is only read by the window modes, topmost first.
pub fn target_area(
    mode: &CaptureMode,
    desktop: &Capture,
    pointer: Option<Point>,
    windows: &[WindowInfo],
    decorations: bool,
) -> Result<Rect, CaptureError> {
    match mode {
        CaptureMode::FullScreen => Ok(desktop.origin),
        CaptureMode::CurrentMonitor => current_monitor(&desktop.monitors, pointer).map(|m| m.rect),
        CaptureMode::Region(rect) => Ok(*rect),
        CaptureMode::ActiveWindow | CaptureMode::WindowUnderCursor => {
            window_area(windows, mode, pointer, decorations, desktop.origin)
        }
    }
}

/// Cuts `area` out of `desktop`, clipped to what the desktop shot covers.
pub fn crop(desktop: &Capture, area: Rect) -> Result<Capture, CaptureError> {
    let clipped = area
        .intersect(&desktop.origin)
        .ok_or(CaptureError::InvalidRegion(area))?;
    let x = (clipped.x - desktop.origin.x) as u32;
    let y = (clipped.y - desktop.origin.y) as u32;
    Ok(Capture {
        image: imageops::crop_imm(&desktop.image, x, y, clipped.w, clipped.h).to_image(),
        origin: clipped,
        monitors: desktop.monitors.clone(),
        title: desktop.title.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(id: u32, rect: Rect, primary: bool) -> Monitor {
        Monitor {
            id,
            name: format!("M{id}"),
            rect,
            scale: 1.0,
            primary,
        }
    }

    fn window(frame: Rect, content: Rect, active: bool) -> WindowInfo {
        WindowInfo {
            frame,
            content,
            active,
            title: None,
        }
    }

    #[test]
    fn current_monitor_prefers_pointer_then_primary_then_first() {
        let left = monitor(0, Rect::new(0, 0, 100, 100), false);
        let right = monitor(1, Rect::new(100, 0, 100, 100), true);
        let all = [left, right];
        let at = |x| current_monitor(&all, Some(Point { x, y: 5 })).unwrap().id;
        assert_eq!(at(10), 0);
        assert_eq!(at(150), 1);
        assert_eq!(at(900), 1);
        assert_eq!(current_monitor(&all, None).unwrap().id, 1);
        assert_eq!(current_monitor(&all[..1], None).unwrap().id, 0);
        assert!(matches!(
            current_monitor(&[], None),
            Err(CaptureError::NoSuchMonitor(0))
        ));
    }

    #[test]
    fn frame_extents_surround_the_content() {
        let frame = frame_from_extents(Rect::new(10, 30, 100, 50), [1, 2, 20, 3]);
        assert_eq!(frame, Rect::new(9, 10, 103, 73));
    }

    fn windows() -> [WindowInfo; 2] {
        let top = window(Rect::new(0, 0, 50, 50), Rect::new(2, 10, 46, 38), false);
        let behind = window(Rect::new(0, 0, 200, 200), Rect::new(2, 10, 196, 188), true);
        [top, behind]
    }

    fn area(mode: CaptureMode, at: Option<Point>, decorations: bool) -> Result<Rect, CaptureError> {
        let desktop = Rect::new(0, 0, 150, 150);
        window_area(&windows(), &mode, at, decorations, desktop)
    }

    #[test]
    fn window_under_cursor_takes_the_topmost_hit() {
        let hit = Some(Point { x: 5, y: 5 });
        assert_eq!(
            area(CaptureMode::WindowUnderCursor, hit, true).unwrap(),
            Rect::new(0, 0, 50, 50)
        );
        let miss = Some(Point { x: 500, y: 5 });
        assert!(matches!(
            area(CaptureMode::WindowUnderCursor, miss, true),
            Err(CaptureError::NoWindow)
        ));
        assert!(area(CaptureMode::WindowUnderCursor, None, true).is_err());
    }

    #[test]
    fn active_window_honours_decorations_and_clips_to_the_desktop() {
        let with = area(CaptureMode::ActiveWindow, None, true).unwrap();
        assert_eq!(with, Rect::new(0, 0, 150, 150));
        let without = area(CaptureMode::ActiveWindow, None, false).unwrap();
        assert_eq!(without, Rect::new(2, 10, 148, 140));
    }

    #[test]
    fn window_fully_off_screen_is_no_window() {
        let off = [window(
            Rect::new(900, 900, 5, 5),
            Rect::new(900, 900, 5, 5),
            true,
        )];
        let result = window_area(
            &off,
            &CaptureMode::ActiveWindow,
            None,
            true,
            Rect::new(0, 0, 100, 100),
        );
        assert!(matches!(result, Err(CaptureError::NoWindow)));
    }
}
