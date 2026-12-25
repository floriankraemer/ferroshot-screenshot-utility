//! The host time clock, which stamps screen frames and which everything else is converted to.

use objc2_core_media::{CMClock, CMSyncConvertTime, CMTime};
use std::time::Duration;

const NANOS: i32 = 1_000_000_000;

pub fn now() -> Duration {
    // SAFETY: the host time clock always exists.
    duration(unsafe { CMClock::host_time_clock().time() })
}

pub fn duration(time: CMTime) -> Duration {
    // SAFETY: a plain value conversion; invalid times give NaN, which maps to zero.
    let seconds = unsafe { time.seconds() };
    Duration::try_from_secs_f64(seconds).unwrap_or_default()
}

pub fn cm_time(at: Duration) -> CMTime {
    let nanos = i64::try_from(at.as_nanos()).unwrap_or(i64::MAX);
    // SAFETY: a plain value constructor.
    unsafe { CMTime::new(nanos, NANOS) }
}

/// Converts a time stamp of `source` to the host time clock.
pub fn to_host(time: CMTime, source: &CMClock) -> Duration {
    // SAFETY: both clocks are alive for the duration of the call.
    let host =
        unsafe { CMSyncConvertTime(time, source.as_ref(), CMClock::host_time_clock().as_ref()) };
    duration(host)
}
