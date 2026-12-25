//! One `moof` and `mdat` pair.

use mp4_atom::{Encode, Mfhd, Moof, Tfdt, Tfhd, Traf, Trun, TrunEntry, TrunSamples};

const KEYFRAME: u32 = 0x0200_0000;
const DEPENDENT: u32 = 0x0101_0000;

pub(super) struct Sample {
    pub data: Vec<u8>,
    /// In the timescale of the track.
    pub duration: u32,
    pub keyframe: bool,
}

/// The samples of one track in this fragment.
pub(super) struct Run {
    pub track_id: u32,
    pub decode_time: u64,
    pub samples: Vec<Sample>,
}

pub(super) fn encode(sequence: u32, runs: &[Run]) -> mp4_atom::Result<Vec<u8>> {
    let mut moof = Moof {
        mfhd: Mfhd {
            sequence_number: sequence,
        },
        traf: runs.iter().map(traf).collect(),
    };
    // The data offsets depend on the size of the box, which does not depend on their values.
    let mut out = Vec::new();
    moof.encode(&mut out)?;
    let mut offset = out.len() + 8;
    for (traf, run) in moof.traf.iter_mut().zip(runs) {
        traf.trun[0].data_offset = Some(offset as i32);
        offset += run.samples.iter().map(|s| s.data.len()).sum::<usize>();
    }
    let data_size = offset - out.len();
    out.clear();
    moof.encode(&mut out)?;
    out.reserve(data_size);
    (data_size as u32).encode(&mut out)?;
    out.extend_from_slice(b"mdat");
    for sample in runs.iter().flat_map(|run| &run.samples) {
        out.extend_from_slice(&sample.data);
    }
    Ok(out)
}

fn traf(run: &Run) -> Traf {
    let entry = |sample: &Sample| TrunEntry {
        duration: Some(sample.duration),
        size: Some(sample.data.len() as u32),
        flags: Some(if sample.keyframe { KEYFRAME } else { DEPENDENT }),
        cts: None,
    };
    Traf {
        tfhd: Tfhd {
            track_id: run.track_id,
            default_base_is_moof: true,
            ..Tfhd::default()
        },
        tfdt: Some(Tfdt {
            base_media_decode_time: run.decode_time,
        }),
        trun: vec![Trun {
            data_offset: Some(0),
            samples: TrunSamples::Explicit(run.samples.iter().map(entry).collect()),
        }],
        ..Traf::default()
    }
}
