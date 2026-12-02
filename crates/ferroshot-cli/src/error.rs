use ferroshot_core::capture::CaptureError;
use std::fmt;

pub const EXIT_USAGE: u8 = 2;
pub const EXIT_CAPTURE_FAILED: u8 = 3;
pub const EXIT_UNAVAILABLE: u8 = 4;
pub const EXIT_WRITE_FAILED: u8 = 5;

#[derive(Debug)]
pub enum CliError {
    Usage(String),
    Capture(CaptureError),
    Output(String),
}

impl CliError {
    pub fn usage(why: impl Into<String>) -> Self {
        Self::Usage(why.into())
    }

    pub fn output(cause: impl fmt::Display) -> Self {
        Self::Output(cause.to_string())
    }

    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) | Self::Capture(CaptureError::NoSuchMonitor(_)) => EXIT_USAGE,
            Self::Capture(CaptureError::PermissionDenied(_) | CaptureError::Unsupported) => {
                EXIT_UNAVAILABLE
            }
            Self::Capture(_) => EXIT_CAPTURE_FAILED,
            Self::Output(_) => EXIT_WRITE_FAILED,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(why) | Self::Output(why) => f.write_str(why),
            Self::Capture(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for CliError {}

impl From<CaptureError> for CliError {
    fn from(err: CaptureError) -> Self {
        Self::Capture(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_failure_kind_has_its_own_exit_code() {
        let code = |err: CliError| err.exit_code();
        assert_eq!(code(CliError::usage("x")), EXIT_USAGE);
        assert_eq!(code(CaptureError::NoSuchMonitor(9).into()), EXIT_USAGE);
        assert_eq!(code(CaptureError::NoWindow.into()), EXIT_CAPTURE_FAILED);
        assert_eq!(code(CaptureError::backend("x").into()), EXIT_CAPTURE_FAILED);
        assert_eq!(code(CaptureError::Unsupported.into()), EXIT_UNAVAILABLE);
        assert_eq!(
            code(CaptureError::PermissionDenied("x".into()).into()),
            EXIT_UNAVAILABLE
        );
        assert_eq!(code(CliError::output("x")), EXIT_WRITE_FAILED);
    }
}
