use std::time::Duration;

pub const SAMPLE_RATE: u32 = 48_000;
/// Interleaved channels of every mixed track.
pub const CHANNELS: usize = 2;

/// Format of the samples a device delivers, already converted to `f32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

/// Output frame index of recording time `at`.
pub(super) fn frame_at(at: Duration) -> u64 {
    let rate = u128::from(SAMPLE_RATE);
    ((at.as_nanos() * rate + 500_000_000) / 1_000_000_000) as u64
}
