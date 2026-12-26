use std::fmt;

pub type Result<T> = std::result::Result<T, RecordError>;

/// What the user has to allow before a recording can start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    ScreenRecording,
    Microphone,
    /// The dialog that asks what to share was declined.
    ScreenShare,
}

/// Causes the user can act on have a variant of their own, which the application translates. The
/// texts of the others are English details. They must never contain key text or other data typed by
/// the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    Unsupported(String),
    PermissionDenied(Permission),
    /// A GStreamer plugin package that is not installed.
    MissingPlugin(String),
    NoEncoder,
    /// Smallest width and height of a region in pixels.
    RegionTooSmall(u32),
    RegionSpansMonitors,
    /// The region is not on the screen that was picked in the dialog of the desktop.
    RegionOffScreen,
    NoActiveWindow,
    /// The recorded screen got another resolution.
    ScreenChanged,
    /// The recorded window went away.
    WindowClosed,
    /// The project file was written by a newer version of Ferroshot.
    NewerProject,
    DeviceLost(String),
    Io(String),
    Backend(String),
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "not supported: {what}"),
            Self::PermissionDenied(what) => write!(f, "permission denied: {what:?}"),
            Self::MissingPlugin(name) => write!(f, "missing GStreamer plugin: {name}"),
            Self::NoEncoder => write!(f, "no H.264 encoder"),
            Self::RegionTooSmall(side) => write!(f, "a region smaller than {side} pixels"),
            Self::RegionSpansMonitors => write!(f, "a region on more than one monitor"),
            Self::RegionOffScreen => write!(f, "the region is outside the recorded screen"),
            Self::NoActiveWindow => write!(f, "there is no active window"),
            Self::ScreenChanged => write!(f, "the size of the recorded screen changed"),
            Self::WindowClosed => write!(f, "the recorded window was closed"),
            Self::NewerProject => write!(f, "the project file has a newer version"),
            Self::DeviceLost(name) => write!(f, "device lost: {name}"),
            Self::Io(why) => write!(f, "cannot read or write a file: {why}"),
            Self::Backend(why) => write!(f, "recording failed: {why}"),
        }
    }
}

impl std::error::Error for RecordError {}

impl From<std::io::Error> for RecordError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}
