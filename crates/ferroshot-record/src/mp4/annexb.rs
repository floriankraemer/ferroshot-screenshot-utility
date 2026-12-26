//! H.264 Annex B access units to the length-prefixed form that MP4 stores.

const SPS: u8 = 7;
const PPS: u8 = 8;
const ACCESS_UNIT_DELIMITER: u8 = 9;

#[derive(Default)]
pub(super) struct AccessUnit<'a> {
    pub sps: Option<&'a [u8]>,
    pub pps: Option<&'a [u8]>,
    /// NAL units without the parameter sets, each behind its 4-byte length.
    pub sample: Vec<u8>,
}

/// The NAL units of `data`, without start codes.
fn units(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut starts = data
        .windows(3)
        .enumerate()
        .filter_map(|(i, w)| (w == [0, 0, 1]).then_some(i + 3))
        .peekable();
    std::iter::from_fn(move || {
        let start = starts.next()?;
        let end = starts.peek().map_or(data.len(), |next| next - 3);
        // Zeros before the next start code belong to it, not to this unit.
        let unit = &data[start..end];
        let used = unit.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
        Some(&unit[..used])
    })
}

pub(super) fn parse(data: &[u8]) -> AccessUnit<'_> {
    let mut unit = AccessUnit::default();
    for nal in units(data).filter(|nal| !nal.is_empty()) {
        match nal[0] & 0x1f {
            SPS => unit.sps = Some(nal),
            PPS => unit.pps = Some(nal),
            ACCESS_UNIT_DELIMITER => {}
            _ => {
                unit.sample
                    .extend_from_slice(&(nal.len() as u32).to_be_bytes());
                unit.sample.extend_from_slice(nal);
            }
        }
    }
    unit
}
