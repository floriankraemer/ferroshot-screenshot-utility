//! Serves every [`CaptureMode`] from a [`Screen`]: one desktop shot, cropped to the requested area.

use super::region::{crop, target_area, target_title};
use super::screen::{Screen, WindowInfo};
use super::{Capture, CaptureError, CaptureMode, CaptureOptions, cursor};

fn windows_for(screen: &dyn Screen, mode: &CaptureMode) -> Result<Vec<WindowInfo>, CaptureError> {
    match mode {
        CaptureMode::ActiveWindow | CaptureMode::WindowUnderCursor => screen.windows(),
        _ => Ok(Vec::new()),
    }
}

pub fn capture(
    screen: &dyn Screen,
    mode: &CaptureMode,
    opts: &CaptureOptions,
) -> Result<Capture, CaptureError> {
    let windows = windows_for(screen, mode)?;
    let desktop = screen.desktop()?;
    let pointer = screen.pointer();
    let area = target_area(mode, &desktop, pointer, &windows, opts.include_decorations)?;
    let mut shot = crop(&desktop, area)?;
    shot.title = target_title(mode, pointer, &windows);
    if opts.include_pointer {
        screen.cursor().inspect(|c| cursor::draw(&mut shot, c));
    }
    Ok(shot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::CaptureBackend;
    use crate::capture::cursor::CursorImage;
    use crate::capture::sys::mock::{MOCK_WINDOW_TITLE, MockBackend, MockScreen, pixel};
    use crate::geometry::{Monitor, Point, Rect};
    use image::{Rgba, RgbaImage};

    fn monitor(id: u32, rect: Rect, primary: bool) -> Monitor {
        Monitor {
            id,
            name: format!("MOCK-{id}"),
            rect,
            scale: 1.0,
            primary,
        }
    }

    fn mock(pointer: Point) -> MockBackend {
        let monitors = vec![
            monitor(0, Rect::new(0, 0, 1280, 720), true),
            monitor(1, Rect::new(-800, 100, 800, 600), false),
            monitor(2, Rect::new(1280, 0, 640, 480), false),
        ];
        MockBackend::new(monitors, Some(pointer))
    }

    fn modes() -> Vec<CaptureMode> {
        vec![
            CaptureMode::FullScreen,
            CaptureMode::CurrentMonitor,
            CaptureMode::ActiveWindow,
            CaptureMode::WindowUnderCursor,
            CaptureMode::Region(Rect::new(10, 20, 30, 40)),
            CaptureMode::Region(Rect::new(-50, 90, 120, 60)),
            CaptureMode::Region(Rect::new(1200, 0, 160, 50)),
            CaptureMode::Region(Rect::new(-900, -10, 3000, 900)),
            CaptureMode::Region(Rect::new(5000, 0, 5, 5)),
            CaptureMode::Region(Rect::new(10, 10, 0, 5)),
        ]
    }

    fn assert_same(
        expected: Result<Capture, CaptureError>,
        got: Result<Capture, CaptureError>,
        mode: &CaptureMode,
    ) {
        match (expected, got) {
            (Ok(e), Ok(g)) => {
                assert_eq!(g.origin, e.origin, "{mode:?}");
                assert_eq!(g.monitors, e.monitors, "{mode:?}");
                assert_eq!(g.title, e.title, "{mode:?}");
                assert!(g.image == e.image, "{mode:?}");
            }
            (Err(e), Err(g)) => assert_eq!(g.to_string(), e.to_string(), "{mode:?}"),
            (e, g) => panic!("{mode:?}: expected {e:?}, got {g:?}"),
        }
    }

    #[test]
    fn cropping_the_desktop_equals_the_direct_capture_for_every_mode() {
        for pointer in [
            Point { x: 640, y: 360 },
            Point { x: -400, y: 300 },
            Point { x: 1500, y: 100 },
        ] {
            let screen = MockScreen::new(mock(pointer));
            for mode in modes() {
                let opts = CaptureOptions::default();
                let expected = screen.backend().capture(&mode, &opts);
                assert_same(expected, capture(&screen, &mode, &opts), &mode);
            }
        }
    }

    #[test]
    fn window_mode_fails_when_the_platform_has_no_window_list() {
        let screen = MockScreen::new(mock(Point { x: 0, y: 0 })).without_windows();
        let result = capture(
            &screen,
            &CaptureMode::ActiveWindow,
            &CaptureOptions::default(),
        );
        assert!(matches!(result, Err(CaptureError::Unsupported)));
        let full = capture(
            &screen,
            &CaptureMode::FullScreen,
            &CaptureOptions::default(),
        );
        assert!(full.is_ok());
    }

    #[test]
    fn a_window_capture_carries_the_window_title_and_other_modes_none() {
        let screen = MockScreen::new(mock(Point { x: 640, y: 360 }));
        let opts = CaptureOptions::default();
        let window = capture(&screen, &CaptureMode::ActiveWindow, &opts).unwrap();
        assert_eq!(window.title.as_deref(), Some(MOCK_WINDOW_TITLE));
        let full = capture(&screen, &CaptureMode::FullScreen, &opts).unwrap();
        assert_eq!(full.title, None);
    }

    fn white_cursor_at(x: i32, y: i32) -> CursorImage {
        CursorImage {
            image: RgbaImage::from_pixel(2, 2, Rgba([255, 255, 255, 255])),
            origin: Point { x, y },
        }
    }

    #[test]
    fn pointer_is_drawn_only_when_requested() {
        let screen =
            MockScreen::new(mock(Point { x: 0, y: 0 })).with_cursor(white_cursor_at(10, 20));
        let mode = CaptureMode::Region(Rect::new(9, 19, 5, 5));
        let plain = capture(&screen, &mode, &CaptureOptions::default()).unwrap();
        assert_eq!(*plain.image.get_pixel(1, 1), pixel(10, 20));
        let opts = CaptureOptions {
            include_pointer: true,
            ..CaptureOptions::default()
        };
        let drawn = capture(&screen, &mode, &opts).unwrap();
        assert_eq!(*drawn.image.get_pixel(1, 1), Rgba([255, 255, 255, 255]));
        assert_eq!(*drawn.image.get_pixel(0, 0), pixel(9, 19));
    }
}
