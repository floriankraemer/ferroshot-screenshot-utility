use crate::capture::cursor::CursorImage;
use crate::capture::screen::{Screen, WindowInfo};
use crate::capture::{Capture, CaptureBackend, CaptureError, CaptureMode, CaptureOptions};
use crate::geometry::{Monitor, Point, Rect};
use image::{Rgba, RgbaImage};

const WINDOW_SIZE: (u32, u32) = (400, 300);

/// Title of the one window every [`MockBackend`] shows.
pub const MOCK_WINDOW_TITLE: &str = "Mock Window";

/// Deterministic backend: every pixel of the virtual desktop has a fixed color given by [`pixel`],
/// so a test can check that a capture of any region holds exactly the pixels at that position.
pub struct MockBackend {
    monitors: Vec<Monitor>,
    pointer: Option<Point>,
}

/// Color of the virtual desktop pixel at `(x, y)`.
pub fn pixel(x: i32, y: i32) -> Rgba<u8> {
    Rgba([
        (x & 0xff) as u8,
        (y & 0xff) as u8,
        ((x + y) & 0xff) as u8,
        255,
    ])
}

impl MockBackend {
    pub fn new(monitors: Vec<Monitor>, pointer: Option<Point>) -> Self {
        Self { monitors, pointer }
    }

    /// One primary 1280x720 monitor at the origin, pointer in its center.
    pub fn single() -> Self {
        let monitor = Monitor {
            id: 0,
            name: "MOCK-0".into(),
            rect: Rect::new(0, 0, 1280, 720),
            scale: 1.0,
            primary: true,
        };
        Self::new(vec![monitor], Some(Point { x: 640, y: 360 }))
    }

    fn desktop(&self) -> Rect {
        self.monitors
            .iter()
            .fold(Rect::default(), |all, m| all.union(&m.rect))
    }

    fn monitor_under_pointer(&self) -> Option<&Monitor> {
        let at = self.pointer?;
        self.monitors.iter().find(|m| m.rect.contains(at))
    }

    fn primary(&self) -> Result<&Monitor, CaptureError> {
        self.monitors
            .iter()
            .find(|m| m.primary)
            .or(self.monitors.first())
            .ok_or(CaptureError::NoSuchMonitor(0))
    }

    fn current_monitor(&self) -> Result<Rect, CaptureError> {
        match self.monitor_under_pointer() {
            Some(monitor) => Ok(monitor.rect),
            None => self.primary().map(|m| m.rect),
        }
    }

    /// A window of fixed size centered on the current monitor.
    fn window(&self) -> Result<Rect, CaptureError> {
        let host = self.current_monitor()?;
        let (w, h) = (WINDOW_SIZE.0.min(host.w), WINDOW_SIZE.1.min(host.h));
        let x = host.x + ((host.w - w) / 2) as i32;
        let y = host.y + ((host.h - h) / 2) as i32;
        Ok(Rect::new(x, y, w, h))
    }

    fn area(&self, mode: &CaptureMode) -> Result<Rect, CaptureError> {
        match mode {
            CaptureMode::FullScreen => Ok(self.desktop()),
            CaptureMode::CurrentMonitor => self.current_monitor(),
            CaptureMode::ActiveWindow | CaptureMode::WindowUnderCursor => self.window(),
            CaptureMode::Region(rect) => self
                .desktop()
                .intersect(rect)
                .ok_or(CaptureError::InvalidRegion(*rect)),
        }
    }
}

impl CaptureBackend for MockBackend {
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError> {
        Ok(self.monitors.clone())
    }

    fn capture(&self, mode: &CaptureMode, _opts: &CaptureOptions) -> Result<Capture, CaptureError> {
        let origin = self.area(mode)?;
        let image = RgbaImage::from_fn(origin.w, origin.h, |x, y| {
            pixel(origin.x + x as i32, origin.y + y as i32)
        });
        let is_window = matches!(
            mode,
            CaptureMode::ActiveWindow | CaptureMode::WindowUnderCursor
        );
        Ok(Capture {
            image,
            origin,
            monitors: self.monitors.clone(),
            title: is_window.then(|| MOCK_WINDOW_TITLE.to_owned()),
        })
    }

    fn pointer(&self) -> Option<Point> {
        self.pointer
    }
}

/// Exposes a [`MockBackend`] through [`Screen`], so the shared desktop-cropping path can be checked
/// against the mock's direct capture.
pub struct MockScreen {
    backend: MockBackend,
    cursor: Option<CursorImage>,
    has_windows: bool,
}

impl MockScreen {
    pub fn new(backend: MockBackend) -> Self {
        Self {
            backend,
            cursor: None,
            has_windows: true,
        }
    }

    pub fn with_cursor(mut self, cursor: CursorImage) -> Self {
        self.cursor = Some(cursor);
        self
    }

    pub fn without_windows(mut self) -> Self {
        self.has_windows = false;
        self
    }

    pub fn backend(&self) -> &MockBackend {
        &self.backend
    }
}

impl Screen for MockScreen {
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError> {
        CaptureBackend::monitors(&self.backend)
    }

    fn pointer(&self) -> Option<Point> {
        CaptureBackend::pointer(&self.backend)
    }

    fn desktop(&self) -> Result<Capture, CaptureError> {
        let opts = CaptureOptions::default();
        self.backend.capture(&CaptureMode::FullScreen, &opts)
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        if !self.has_windows {
            return Err(CaptureError::Unsupported);
        }
        let rect = self.backend.window()?;
        Ok(vec![WindowInfo {
            frame: rect,
            content: rect,
            active: true,
            title: Some(MOCK_WINDOW_TITLE.to_owned()),
        }])
    }

    fn cursor(&self) -> Option<CursorImage> {
        self.cursor.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_capture_holds_the_pixels_at_that_position() {
        let backend = MockBackend::single();
        let region = Rect::new(100, 50, 20, 10);
        let capture = backend
            .capture(&CaptureMode::Region(region), &CaptureOptions::default())
            .unwrap();
        assert_eq!(capture.origin, region);
        assert_eq!(*capture.image.get_pixel(3, 4), pixel(103, 54));
    }

    #[test]
    fn region_is_clipped_to_the_desktop_and_rejected_outside() {
        let backend = MockBackend::single();
        let opts = CaptureOptions::default();
        let clipped = backend
            .capture(&CaptureMode::Region(Rect::new(1270, 0, 50, 5)), &opts)
            .unwrap();
        assert_eq!(clipped.origin, Rect::new(1270, 0, 10, 5));
        let outside = CaptureMode::Region(Rect::new(5000, 0, 5, 5));
        assert!(matches!(
            backend.capture(&outside, &opts),
            Err(CaptureError::InvalidRegion(_))
        ));
    }

    #[test]
    fn full_screen_spans_all_monitors() {
        let side = Monitor {
            id: 1,
            name: "MOCK-1".into(),
            rect: Rect::new(-800, 0, 800, 600),
            scale: 1.0,
            primary: false,
        };
        let mut monitors = MockBackend::single().monitors;
        monitors.push(side);
        let backend = MockBackend::new(monitors, None);
        let capture = backend
            .capture(&CaptureMode::FullScreen, &CaptureOptions::default())
            .unwrap();
        assert_eq!(capture.origin, Rect::new(-800, 0, 2080, 720));
    }
}
