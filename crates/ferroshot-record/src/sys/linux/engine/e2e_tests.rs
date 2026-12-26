//! Records an X server for a few seconds and exports the result. It captures whatever `DISPLAY`
//! shows, so it is ignored and needs `FERROSHOT_E2E=1`; run it under `xvfb-run` only. Needs
//! `xdotool`.

use super::{export, plugins, recording};
use crate::project::{Entry, Project};
use crate::{
    ExportRequest, InputEvent, InputKind, RecorderEvent, Recording as _, RecordingRequest,
    RecordingSettings, Rect, Target,
};
use ferroshot_core::settings::recording::{AudioSource, EffectsMode, KeyFilter};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::AppSink;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// Decodes a stream of a finished file into the sink named `out`.
fn decode(path: &Path, branch: &str) -> Vec<gst::Sample> {
    let pipeline = plugins::parse(&format!(
        "filesrc name=in ! qtdemux name=demux {branch} ! appsink name=out sync=false"
    ))
    .unwrap();
    let file = plugins::element(&pipeline, "in").unwrap();
    file.set_property("location", path);
    let sink = plugins::element(&pipeline, "out").unwrap();
    let sink = sink.downcast::<AppSink>().unwrap();
    pipeline.set_state(gst::State::Playing).unwrap();
    let samples = std::iter::from_fn(|| sink.pull_sample().ok()).collect();
    pipeline.set_state(gst::State::Null).unwrap();
    samples
}

fn decoded_frames(path: &Path) -> u64 {
    decode(path, "demux.video_0 ! h264parse ! avdec_h264").len() as u64
}

/// The brightness of the top left corner in the last frame. The screen is black, and what a decoder
/// cannot decode is grey.
fn last_corner(path: &Path) -> u8 {
    let frames = decode(path, "demux.video_0 ! h264parse ! avdec_h264");
    let buffer = frames.last().unwrap().buffer().unwrap();
    buffer.map_readable().unwrap()[0]
}

/// When the click sound starts, in seconds.
fn first_sound(path: &Path) -> f64 {
    let branch = "demux.audio_0 ! aacparse ! avdec_aac ! audioconvert \
                  ! audio/x-raw,format=F32LE,channels=1,layout=interleaved";
    let mut before = 0;
    for sample in decode(path, branch) {
        let data = sample.buffer().unwrap().map_readable().unwrap();
        let words = data.as_chunks::<4>().0;
        let loud = |bytes: &[u8; 4]| f32::from_le_bytes(*bytes).abs() > 0.02;
        if let Some(index) = words.iter().position(loud) {
            return (before + index) as f64 / 48_000.0;
        }
        before += words.len();
    }
    panic!("the click is not in the audio");
}

/// When the mouse button went down, as the project file has it.
fn first_click(project: &Path) -> f64 {
    let entries = Project::read(project).unwrap().entries;
    let click = entries.iter().find_map(|entry| match entry {
        Entry::Input(InputEvent {
            at,
            kind: InputKind::Button { pressed: true, .. },
        }) => Some(at.as_secs_f64()),
        _ => None,
    });
    click.unwrap()
}

fn pause(millis: u64) {
    thread::sleep(Duration::from_millis(millis));
}

fn xdotool(args: &[&str]) {
    let status = Command::new("xdotool").args(args).status().unwrap();
    assert!(status.success());
    pause(150);
}

fn record(output: &Path, settings: RecordingSettings) -> crate::Summary {
    let (events, received) = mpsc::channel();
    let request = RecordingRequest {
        target: Target::Region(Rect::new(0, 0, 640, 360)),
        output: output.into(),
        settings,
        include_pointer: true,
    };
    let mut running = recording::start(request, events).unwrap();
    pause(500);
    xdotool(&["mousemove", "100", "100"]);
    xdotool(&["click", "1"]);
    xdotool(&["key", "ctrl+s"]);
    xdotool(&["mousemove", "300", "200"]);
    running.pause();
    pause(1000);
    running.resume();
    // Long enough for a second keyframe interval.
    pause(2800);
    let summary = Box::new(running).stop().unwrap();
    for event in received.try_iter() {
        println!("event: {event:?}");
        assert!(!matches!(event, RecorderEvent::Failed(_)));
    }
    summary
}

#[test]
#[ignore = "captures the X display; see the module comment"]
fn records_and_exports_an_x_display() {
    if std::env::var_os("FERROSHOT_E2E").is_none() {
        return;
    }
    // Xvfb resets itself whenever its last client leaves.
    let _connection = x11rb::connect(None).unwrap();
    let dir = std::env::var_os("FERROSHOT_E2E_DIR").map_or_else(std::env::temp_dir, Into::into);
    println!("capabilities: {:?}", super::capabilities());
    println!("devices: {:?}", super::audio_devices());
    let mut settings = RecordingSettings::default();
    settings.keys.show = true;
    settings.keys.filter = KeyFilter::ShortcutsOnly;
    settings.keys.display_ms = 5000;
    settings.cursor.click_sound = true;
    if let Ok(devices) = super::audio_devices() {
        settings.audio.devices = devices
            .into_iter()
            .take(1)
            .map(|d| AudioSource {
                id: d.id,
                volume: 100,
            })
            .collect();
    }

    let burned = record(&dir.join("burned.mp4"), settings.clone());
    println!("burned: {burned:?}");
    // The ripple alone takes 0.4 s, which is 24 frames, or half of that on a busy machine.
    assert!(burned.frames > 12, "the ripple and the keys move");
    assert_eq!(decoded_frames(&burned.path), burned.frames);
    assert!(last_corner(&burned.path) < 32);
    assert!(
        burned.duration < Duration::from_secs(5),
        "the pause is cut out"
    );

    settings.effects_mode = EffectsMode::SeparateLayer;
    let layered = record(&dir.join("layered.mp4"), settings.clone());
    println!("layered: {layered:?}");
    assert_eq!(decoded_frames(&layered.path), layered.frames);
    assert!(last_corner(&layered.path) < 32);
    let project = layered.project.clone().unwrap();
    let late = first_sound(&layered.path) - first_click(&project);
    assert!(late.abs() < 0.01, "the click sound is {late} s late");
    let request = ExportRequest {
        video: layered.path,
        project: layered.project.unwrap(),
        output: dir.join("exported.mp4"),
        settings,
    };
    let (events, received) = mpsc::channel();
    export::run(&request, &events).unwrap();
    assert!(
        received
            .try_iter()
            .any(|e| e == RecorderEvent::ExportProgress(1.0))
    );
    let expected = layered.duration.as_secs_f64() * f64::from(request.settings.fps);
    let exported = decoded_frames(&request.output) as f64;
    println!("exported: {exported} of {expected} frames");
    assert!((exported - expected).abs() <= 1.0);
    assert!(last_corner(&request.output) < 32);
    let late = first_sound(&request.output) - first_click(&request.project);
    assert!(late.abs() < 0.01, "the exported click is {late} s late");
}
