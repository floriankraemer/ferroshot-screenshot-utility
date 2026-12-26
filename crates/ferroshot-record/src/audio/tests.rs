use super::*;
use ferroshot_core::settings::recording::{AudioSource, TrackLayout};

const MONO_48K: InputFormat = InputFormat {
    sample_rate: SAMPLE_RATE,
    channels: 1,
};

fn settings(volumes: &[u32], layout: TrackLayout, separate: bool) -> AudioSettings {
    AudioSettings {
        devices: volumes
            .iter()
            .enumerate()
            .map(|(i, &volume)| AudioSource {
                id: i.to_string(),
                volume,
            })
            .collect(),
        track_layout: layout,
        separate_click_track: separate,
    }
}

impl Mixer {
    /// Everything up to `until` in one piece.
    fn pull(&mut self, until: Duration) -> Vec<Vec<f32>> {
        let mut out = vec![Vec::new(); self.tracks().len()];
        while let Some(piece) = self.mix(until) {
            for (track, samples) in out.iter_mut().zip(piece) {
                track.extend(samples);
            }
        }
        out
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |max, s| max.max(s.abs()))
}

#[test]
fn routing_of_all_layouts() {
    use Track::{Clicks, Device, Mixed};
    let of = |devices: &[u32], layout, separate, clicks| {
        Mixer::new(&settings(devices, layout, separate), clicks, 50)
            .tracks()
            .to_vec()
    };
    let two = [100, 100];
    assert_eq!(of(&two, TrackLayout::Mixed, false, true), [Mixed]);
    assert_eq!(of(&two, TrackLayout::Mixed, true, true), [Mixed, Clicks]);
    assert_eq!(
        of(&two, TrackLayout::PerDevice, false, true),
        [Device(0), Device(1)]
    );
    assert_eq!(
        of(&two, TrackLayout::PerDevice, true, true),
        [Device(0), Device(1), Clicks]
    );
    assert_eq!(of(&two, TrackLayout::Mixed, true, false), [Mixed]);
    assert_eq!(of(&[], TrackLayout::Mixed, false, true), [Mixed]);
    assert_eq!(of(&[], TrackLayout::Mixed, true, true), [Clicks]);
    assert_eq!(of(&[], TrackLayout::PerDevice, false, true), [Clicks]);
    assert!(of(&[], TrackLayout::Mixed, false, false).is_empty());
}

#[test]
fn clicks_reach_only_their_track() {
    for separate in [false, true] {
        let audio = settings(&[100, 100], TrackLayout::PerDevice, separate);
        let mut mixer = Mixer::new(&audio, true, 100);
        mixer.click(ms(10));
        let out = mixer.pull(ms(100));
        let loud: Vec<bool> = out.iter().map(|t| peak(t) > 0.1).collect();
        if separate {
            assert_eq!(loud, [false, false, true]);
        } else {
            assert_eq!(loud, [true, false]);
        }
        let clicks = out.iter().find(|t| peak(t) > 0.1).unwrap();
        assert_eq!(peak(&clicks[..960]), 0.0);
        assert_eq!(peak(&clicks[960 + 2400..]), 0.0);
    }
}

#[test]
fn a_click_spanning_two_calls_is_continuous() {
    let audio = settings(&[], TrackLayout::Mixed, false);
    let click = |parts: &[u64]| {
        let mut mixer = Mixer::new(&audio, true, 100);
        mixer.click(Duration::ZERO);
        parts
            .iter()
            .flat_map(|&t| mixer.pull(ms(t)).remove(0))
            .collect::<Vec<f32>>()
    };
    assert_eq!(click(&[40]), click(&[7, 40]));
}

#[test]
fn gain_is_applied_and_sums_never_clip() {
    let audio = settings(&[50, 100], TrackLayout::Mixed, false);
    let mut mixer = Mixer::new(&audio, false, 0);
    mixer.push(0, MONO_48K, Duration::ZERO, &[0.5; 480]);
    let quiet = mixer.pull(ms(10)).remove(0);
    assert!((quiet[100] - 0.25).abs() < 1e-4);
    mixer.push(0, MONO_48K, ms(10), &[1.0; 480]);
    mixer.push(1, MONO_48K, ms(10), &[1.0; 480]);
    let loud = mixer.pull(ms(20)).remove(0);
    assert!(loud[500] > 0.9 && peak(&loud) <= 1.0);
}

#[test]
fn any_rate_and_channel_count_becomes_48k_stereo() {
    for (sample_rate, channels) in [(44_100, 1), (96_000, 2), (16_000, 6)] {
        let audio = settings(&[100], TrackLayout::Mixed, false);
        let mut mixer = Mixer::new(&audio, false, 0);
        let format = InputFormat {
            sample_rate,
            channels,
        };
        let block = vec![0.25; sample_rate as usize / 100 * usize::from(channels)];
        for i in 0..100 {
            mixer.push(0, format, ms(i * 10), &block);
        }
        let out = mixer.pull(ms(990)).remove(0);
        assert_eq!(out.len(), 990 * 48 * CHANNELS);
        assert!(out.iter().all(|s| (s - 0.25).abs() < 1e-4), "{sample_rate}");
    }
}

#[test]
fn a_drifting_clock_stays_in_step_without_gaps() {
    let audio = settings(&[100], TrackLayout::Mixed, false);
    let mut mixer = Mixer::new(&audio, false, 0);
    // The device delivers 0.2 % fewer samples than the recording clock expects.
    let block = [0.5; 479];
    let mut out = Vec::new();
    for i in 0..3000 {
        mixer.push(0, MONO_48K, ms(i * 10), &block);
        out.extend(mixer.pull(ms(i * 10).saturating_sub(ms(100))).remove(0));
    }
    assert!(out.iter().all(|s| (s - 0.5).abs() < 1e-4));
}

#[test]
fn gaps_lost_devices_and_missing_input_are_silence() {
    let audio = settings(&[100], TrackLayout::Mixed, false);
    let mut mixer = Mixer::new(&audio, false, 0);
    mixer.push(0, MONO_48K, Duration::ZERO, &[0.5; 480]);
    mixer.push(0, MONO_48K, ms(200), &[0.5; 480]);
    let out = mixer.pull(ms(300)).remove(0);
    let at = |t: usize| out[t * 48 * CHANNELS];
    assert_eq!((at(5), at(100), at(205), at(250)), (0.5, 0.0, 0.5, 0.0));
    mixer.device_lost(0);
    mixer.push(0, MONO_48K, ms(300), &[0.5; 480]);
    assert_eq!(peak(&mixer.pull(ms(400)).remove(0)), 0.0);
}

#[test]
fn late_data_is_trimmed_and_the_buffer_is_bounded() {
    let audio = settings(&[100], TrackLayout::Mixed, false);
    let mut mixer = Mixer::new(&audio, false, 0);
    mixer.pull(ms(100));
    mixer.push(0, MONO_48K, ms(95), &[0.5; 480]);
    let out = mixer.pull(ms(110)).remove(0);
    assert_eq!((out[0], out[5 * 48 * CHANNELS]), (0.5, 0.0));
    for i in 0..300 {
        mixer.push(0, MONO_48K, ms(110 + i * 10), &[0.5; 480]);
    }
    let out = mixer.pull(ms(3110)).remove(0);
    assert_eq!(out[0], 0.0);
    // The 5 ms left open by the trimmed block is closed gradually, so look before the very end.
    assert_eq!(out[out.len() - 10 * 48 * CHANNELS], 0.5);
}

#[test]
fn the_priming_of_the_encoder_is_left_out() {
    let audio = settings(&[], TrackLayout::Mixed, false);
    let mut mixer = Mixer::new(&audio, true, 100).without_first(1024);
    mixer.click(ms(50));
    let out = mixer.pull(ms(100)).remove(0);
    let start = out.iter().position(|s| s.abs() > 0.0).unwrap() / CHANNELS;
    assert!((2400 - 1024..2400 - 1000).contains(&start), "{start}");
}

#[test]
fn a_long_gap_is_mixed_in_small_pieces() {
    let audio = settings(&[], TrackLayout::Mixed, false);
    let mut mixer = Mixer::new(&audio, true, 100);
    let piece = mixer.mix(Duration::from_secs(36_000)).unwrap().remove(0);
    assert_eq!(piece.len(), 24_000 * CHANNELS);
}
