//! What the user picked to record, resolved into a recorder target when the recording starts.

use ferroshot_core::capture::region::current_monitor;
use ferroshot_core::geometry::{Monitor, Point};
use ferroshot_record::Target;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecordChoice {
    /// The monitor under the pointer, else the primary one.
    #[default]
    CurrentMonitor,
    Monitor(u32),
    /// The user drags it on the region overlay first.
    Region,
    ActiveWindow,
}

impl RecordChoice {
    /// `None` for a region, which has to be selected first, and when there is no monitor.
    pub fn target(self, monitors: &[Monitor], pointer: Option<Point>) -> Option<Target> {
        match self {
            Self::CurrentMonitor => current_monitor(monitors, pointer)
                .ok()
                .map(|monitor| Target::Monitor(monitor.id)),
            Self::Monitor(id) => Some(Target::Monitor(id)),
            Self::ActiveWindow => Some(Target::ActiveWindow),
            Self::Region => None,
        }
    }
}
