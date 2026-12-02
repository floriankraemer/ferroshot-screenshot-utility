use super::wayland::WaylandScreen;
use super::x11::X11Screen;
use crate::capture::screen::Screen;
use crate::capture::{Capture, CaptureBackend, CaptureError, CaptureMode, CaptureOptions, compose};
use crate::geometry::{Monitor, Point};
use std::env;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Session {
    Wayland,
    X11,
}

fn present(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.is_empty())
}

/// Wayland wins whenever it is running: under XWayland an X11 grab only sees X clients.
fn detect(
    wayland_display: Option<&str>,
    session_type: Option<&str>,
    display: Option<&str>,
) -> Option<Session> {
    if wayland_display.is_some() || session_type == Some("wayland") {
        return Some(Session::Wayland);
    }
    display.map(|_| Session::X11)
}

fn current_session() -> Option<Session> {
    detect(
        present("WAYLAND_DISPLAY").as_deref(),
        present("XDG_SESSION_TYPE").as_deref(),
        present("DISPLAY").as_deref(),
    )
}

/// X11 sessions are captured through x11rb; Wayland sessions through the desktop portal.
pub struct LinuxBackend;

impl LinuxBackend {
    fn screen(&self) -> Result<Box<dyn Screen>, CaptureError> {
        match current_session() {
            Some(Session::Wayland) => Ok(Box::new(WaylandScreen)),
            Some(Session::X11) => Ok(Box::new(X11Screen::connect()?)),
            None => Err(CaptureError::Unsupported),
        }
    }
}

impl CaptureBackend for LinuxBackend {
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError> {
        self.screen()?.monitors()
    }

    fn capture(&self, mode: &CaptureMode, opts: &CaptureOptions) -> Result<Capture, CaptureError> {
        compose::capture(self.screen()?.as_ref(), mode, opts)
    }

    fn pointer(&self) -> Option<Point> {
        self.screen().ok()?.pointer()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_is_preferred_over_xwayland() {
        let found = detect(Some("wayland-0"), None, Some(":0"));
        assert_eq!(found, Some(Session::Wayland));
        assert_eq!(
            detect(None, Some("wayland"), Some(":0")),
            Some(Session::Wayland)
        );
    }

    #[test]
    fn plain_x11_and_headless() {
        assert_eq!(detect(None, Some("x11"), Some(":0")), Some(Session::X11));
        assert_eq!(detect(None, Some("tty"), None), None);
    }
}
