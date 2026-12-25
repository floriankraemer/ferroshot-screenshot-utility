use std::fmt;

pub type Result<T> = std::result::Result<T, RecordError>;

/// Messages must never contain key text or other data typed by the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    Unsupported(String),
    PermissionDenied(String),
    DeviceLost(String),
    Io(String),
    Backend(String),
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "not supported: {what}"),
            Self::PermissionDenied(what) => write!(f, "permission denied: {what}"),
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
