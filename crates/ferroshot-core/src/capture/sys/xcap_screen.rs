//! Windows and macOS sessions through xcap. It reports no cursor image, so the pointer cannot be drawn.

use crate::capture::cursor::CursorImage;
use crate::capture::region::desktop_rect;
use crate::capture::scaling::{desktop_factor, scale_rect};
use crate::capture::screen::{Screen, WindowInfo};
use crate::capture::{Capture, CaptureError};
use crate::geometry::{Monitor, Point, Rect};
use image::{RgbaImage, imageops};

pub struct XcapScreen {
    /// True where xcap and `pointer` report logical points; every rectangle is then multiplied by the
    /// desktop factor to get physical pixels.
    pub logical_points: bool,
    /// Pointer position in the same unit as xcap.
    pub pointer: fn() -> Option<Point>,
}

struct Output {
    handle: xcap::Monitor,
    monitor: Monitor,
}

fn xcap_error(error: xcap::XCapError) -> CaptureError {
    CaptureError::backend(error)
}

impl XcapScreen {
    fn factor(&self, handles: &[xcap::Monitor]) -> Result<f32, CaptureError> {
        if !self.logical_points {
            return Ok(1.0);
        }
        let scales: Result<Vec<f32>, _> = handles.iter().map(xcap::Monitor::scale_factor).collect();
        Ok(desktop_factor(&scales.map_err(xcap_error)?))
    }

    fn outputs(&self) -> Result<Vec<Output>, CaptureError> {
        let handles = xcap::Monitor::all().map_err(xcap_error)?;
        let factor = self.factor(&handles)?;
        handles
            .into_iter()
            .map(|handle| output(handle, factor))
            .collect()
    }

    fn window_info(
        &self,
        window: &xcap::Window,
        factor: f32,
    ) -> Result<Option<WindowInfo>, CaptureError> {
        let rect = Rect::new(
            window.x().map_err(xcap_error)?,
            window.y().map_err(xcap_error)?,
            window.width().map_err(xcap_error)?,
            window.height().map_err(xcap_error)?,
        );
        let title = window.title().map_err(xcap_error)?;
        let listed =
            !rect.is_empty() && !window.is_minimized().map_err(xcap_error)? && !title.is_empty();
        if !listed {
            return Ok(None);
        }
        let rect = scale_rect(rect, factor);
        Ok(Some(WindowInfo {
            frame: rect,
            content: rect,
            active: window.is_focused().map_err(xcap_error)?,
            title: Some(title),
        }))
    }
}

fn output(handle: xcap::Monitor, factor: f32) -> Result<Output, CaptureError> {
    let logical = Rect::new(
        handle.x().map_err(xcap_error)?,
        handle.y().map_err(xcap_error)?,
        handle.width().map_err(xcap_error)?,
        handle.height().map_err(xcap_error)?,
    );
    let monitor = Monitor {
        id: handle.id().map_err(xcap_error)?,
        name: handle.name().map_err(xcap_error)?,
        rect: scale_rect(logical, factor),
        scale: handle.scale_factor().map_err(xcap_error)?,
        primary: handle.is_primary().map_err(xcap_error)?,
    };
    Ok(Output { handle, monitor })
}

fn paste(canvas: &mut RgbaImage, mut shot: RgbaImage, rect: Rect, origin: Rect) {
    if shot.dimensions() != (rect.w, rect.h) {
        shot = imageops::resize(&shot, rect.w, rect.h, imageops::FilterType::Triangle);
    }
    imageops::replace(
        canvas,
        &shot,
        i64::from(rect.x) - i64::from(origin.x),
        i64::from(rect.y) - i64::from(origin.y),
    );
}

impl Screen for XcapScreen {
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError> {
        Ok(self.outputs()?.into_iter().map(|o| o.monitor).collect())
    }

    fn pointer(&self) -> Option<Point> {
        let at = (self.pointer)()?;
        if !self.logical_points {
            return Some(at);
        }
        let handles = xcap::Monitor::all().ok()?;
        let factor = self.factor(&handles).ok()?;
        let scaled = scale_rect(Rect::new(at.x, at.y, 0, 0), factor);
        Some(Point {
            x: scaled.x,
            y: scaled.y,
        })
    }

    fn desktop(&self) -> Result<Capture, CaptureError> {
        let outputs = self.outputs()?;
        let monitors: Vec<Monitor> = outputs.iter().map(|o| o.monitor.clone()).collect();
        let origin = desktop_rect(&monitors);
        if origin.is_empty() {
            return Err(CaptureError::NoSuchMonitor(0));
        }
        let mut image = RgbaImage::new(origin.w, origin.h);
        for output in outputs {
            let shot = output.handle.capture_image().map_err(xcap_error)?;
            paste(&mut image, shot, output.monitor.rect, origin);
        }
        Ok(Capture {
            image,
            origin,
            monitors,
            title: None,
        })
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        let handles = xcap::Monitor::all().map_err(xcap_error)?;
        let factor = self.factor(&handles)?;
        let mut stacked: Vec<(i32, WindowInfo)> = Vec::new();
        for window in xcap::Window::all().map_err(xcap_error)? {
            let info = self.window_info(&window, factor);
            if let (Ok(z), Ok(Some(info))) = (window.z(), info) {
                stacked.push((z, info));
            }
        }
        stacked.sort_by_key(|(z, _)| std::cmp::Reverse(*z));
        Ok(stacked.into_iter().map(|(_, info)| info).collect())
    }

    fn cursor(&self) -> Option<CursorImage> {
        None
    }
}
