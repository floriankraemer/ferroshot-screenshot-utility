//! Records an X server for a few seconds and exports the result. It captures whatever `DISPLAY`
//! shows, so it is ignored and needs `FERROSHOT_E2E=1`; run it under `xvfb-run` only. Needs
//! `xdotool`.

use super::{export, recording};
use crate::{
    ExportRequest, RecorderEvent, Recording as _, RecordingRequest, RecordingSettings, Rect, Target,
};
use ferroshot_core::settings::recording::{AudioSource, EffectsMode, KeyFilter};
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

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
    pause(800);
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
    assert!(burned.frames > 30);
    assert!(
        burned.duration < Duration::from_secs(3),
        "the pause is cut out"
    );

    settings.effects_mode = EffectsMode::SeparateLayer;
    let layered = record(&dir.join("layered.mp4"), settings.clone());
    println!("layered: {layered:?}");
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
    assert!(request.output.metadata().unwrap().len() > 1000);
}
