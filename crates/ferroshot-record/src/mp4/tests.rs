use super::*;
use mp4_atom::{Any, ReadFrom, TrunEntry};
use std::io::Cursor;

const SPS_PPS_IDR: &[u8] = &[
    0, 0, 0, 1, 0x67, 0x64, 0x00, 0x1f, 0xac, 0, 0, 0, 1, 0x68, 0xee, 0x3c, 0x80, 0, 0, 1, 0x65,
    0x88, 0x84,
];
const P_FRAME: &[u8] = &[0, 0, 0, 1, 0x09, 0x10, 0, 0, 0, 1, 0x41, 0x9a, 0x02];

fn video() -> VideoConfig {
    VideoConfig {
        width: 320,
        height: 240,
        fps: 60,
    }
}

fn mic() -> AudioConfig {
    AudioConfig {
        sample_rate: 48_000,
        channels: 2,
        name: "Microphone".into(),
    }
}

fn atoms(mut data: &[u8]) -> Vec<Any> {
    std::iter::from_fn(|| <Option<Any>>::read_from(&mut data).unwrap()).collect()
}

fn recording() -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let mut writer = Writer::new(&mut out, video(), vec![mic()]).unwrap();
    let ms = Duration::from_millis;
    writer.write_video(P_FRAME, ms(0), false).unwrap();
    writer.write_video(SPS_PPS_IDR, ms(0), true).unwrap();
    writer.write_audio(0, &[1, 2, 3], ms(0)).unwrap();
    writer.write_video(P_FRAME, ms(100), false).unwrap();
    writer.write_video(SPS_PPS_IDR, ms(2000), true).unwrap();
    writer.write_audio(0, &[4, 5], ms(21)).unwrap();
    writer.finish().unwrap();
    out.into_inner()
}

#[test]
fn each_keyframe_starts_a_fragment_with_variable_durations() {
    let atoms = atoms(&recording());
    let Any::Moov(moov) = &atoms[1] else {
        panic!("moov expected");
    };
    let duration = moov.mvex.as_ref().unwrap().mehd.as_ref().unwrap();
    assert_eq!(duration.fragment_duration, 2016);
    assert_eq!(moov.trak.len(), 2);
    assert_eq!(moov.trak[1].mdia.hdlr.name, "Microphone");
    let moofs: Vec<_> = atoms
        .iter()
        .filter_map(|a| match a {
            Any::Moof(moof) => Some(moof),
            _ => None,
        })
        .collect();
    assert_eq!(moofs.len(), 2);
    let durations: Vec<_> = moofs[0].traf[0].trun[0]
        .samples
        .iter()
        .map(|s| (s.duration.unwrap(), s.size.unwrap()))
        .collect();
    assert_eq!(durations, [(9_000, 7), (171_000, 7)]);
    assert_eq!(
        moofs[1].traf[0]
            .tfdt
            .as_ref()
            .unwrap()
            .base_media_decode_time,
        180_000
    );
    assert_eq!(
        moofs[1].traf[0].trun[0]
            .samples
            .iter()
            .next()
            .unwrap()
            .duration,
        Some(1_500)
    );
}

#[test]
fn the_audio_reads_back_unchanged() {
    let data = recording();
    let mut reader = Reader::new(data.as_slice()).unwrap();
    assert_eq!(reader.tracks(), [mic()]);
    let mut packets = Vec::new();
    while let Some(more) = reader.next_fragment().unwrap() {
        packets.extend(more);
    }
    let bytes: Vec<_> = packets.iter().map(|p| p.data.clone()).collect();
    assert_eq!(bytes, [vec![1, 2, 3], vec![4, 5]]);
    assert_eq!(packets[1].pts.as_micros(), 21_333);
}

#[test]
fn the_video_duration_includes_the_last_frame() {
    let duration = video_duration(recording().as_slice()).unwrap();
    assert_eq!(duration.as_millis(), 2016);
}

#[test]
fn a_recording_without_a_keyframe_is_an_error() {
    let mut out = Cursor::new(Vec::new());
    let mut writer = Writer::new(&mut out, video(), Vec::new()).unwrap();
    writer.write_video(P_FRAME, Duration::ZERO, false).unwrap();
    assert!(writer.finish().is_err());
}

#[test]
fn a_still_picture_without_keyframes_does_not_wait_in_memory() {
    let mut out = Cursor::new(Vec::new());
    let mut writer = Writer::new(&mut out, video(), Vec::new()).unwrap();
    let ms = Duration::from_millis;
    writer.write_video(SPS_PPS_IDR, ms(0), true).unwrap();
    for at in [1000, 2000, 3000, 4000] {
        writer.write_video(P_FRAME, ms(at), false).unwrap();
    }
    drop(writer);
    assert_eq!(video_duration(out.get_ref().as_slice()), Ok(ms(4000)));
}

#[test]
fn hostile_runs_are_cut_off() {
    let entry = |size| TrunEntry {
        size: Some(size),
        ..TrunEntry::default()
    };
    let run = read::Run {
        track: 0,
        rate: 48_000,
        start: 0,
    };
    let mut packets = Vec::new();
    run.read([entry(0)].into_iter(), &[1; 4], &mut 0, &mut packets);
    run.read([entry(9)].into_iter(), &[1; 4], &mut 0, &mut packets);
    assert!(packets.is_empty());
}
