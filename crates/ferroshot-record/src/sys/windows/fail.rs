//! Turns COM errors into [`RecordError`] with the step that failed.

use crate::{RecordError, Result};

pub(super) trait Context<T> {
    fn during(self, step: &str) -> Result<T>;
}

impl<T> Context<T> for windows::core::Result<T> {
    fn during(self, step: &str) -> Result<T> {
        self.map_err(|err| {
            RecordError::Backend(format!(
                "{step}: {} ({:#010x})",
                err.message(),
                err.code().0
            ))
        })
    }
}
