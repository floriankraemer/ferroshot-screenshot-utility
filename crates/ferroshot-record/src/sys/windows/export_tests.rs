//! Exports a drawn recording through the real encoder and decoder of this computer. Nothing is
//! captured. Ignored because it needs a graphics card.

use super::d3d::Gpu;
use super::encoder::Config;
use super::pipeline::Pipeline;
use super::{com, export};
use crate::effects::{Pixmap, Sprite};
use crate::mp4::{self, AudioConfig, Muxer, VideoConfig};
use crate::project::{self, Entry, Header, VERSION, Writer};
use crate::{
    ExportRequest, InputEvent, InputKind, Modifiers, MouseButton, Point, PointerImage,
    RecordingSettings, Result,
};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;

const SIZE: (u32, u32) = (640, 360);
const FPS: u32 = 30;
/// Two seconds, but only every tenth frame exists, as on a nearly still screen.
const FRAMES: u32 = 60;
const STEP: usize = 10;

fn plain(width: u32, height: u32, colour: [u8; 4]) -> Arc<Pixmap> {
    let mut image = Pixmap::new(width, height).unwrap();
    let pixels = image.data_mut().as_chunks_mut::<4>().0;
    pixels.fill(colour);
    Arc::new(image)
}

fn time(frame: u32) -> Duration {
    Duration::from_secs(1) / FPS * frame
}

fn write_video(path: &Path) -> Result<()> {
    let gpu = Gpu::new()?;
    let (width, height) = SIZE;
    let fps = FPS;
    let mut pipeline = Pipeline::new(&gpu, Config { width, height, fps })?;
    let audio = AudioConfig {
        sample_rate: 48_000,
        channels: 2,
        name: "Audio".into(),
    };
    let muxer = Muxer::create(path, VideoConfig { width, height, fps }, vec![audio])?;
    let (back, square) = (
        plain(width, height, [40, 80, 160, 255]),
        plain(40, 40, [255; 4]),
    );
    let mut packets = Vec::new();
    for frame in (0..FRAMES).step_by(STEP) {
        let sprite = |x, y, image: &Arc<Pixmap>| Sprite {
            x,
            y,
            image: image.clone(),
        };
        let sprites = [sprite(0, 0, &back), sprite(frame as i32 * 5, 20, &square)];
        while !pipeline.emit(&sprites, time(frame), &mut packets)? {
            std::thread::sleep(Duration::from_millis(1));
        }
        muxer.write_audio(0, &[0x21, 0x10, 0x04, 0x60, 0x8c, 0x1c], Duration::ZERO)?;
        muxer.write_video(&mut packets)?;
    }
    pipeline.encoder.drain(&mut packets)?;
    muxer.write_video(&mut packets)?;
    muxer.finish()
}

fn write_project(path: &Path) -> Result<()> {
    let header = Header {
        version: VERSION,
        width: SIZE.0,
        height: SIZE.1,
        fps: FPS,
        scale: 1.0,
    };
    let at = Point { x: 320, y: 200 };
    let image = PointerImage {
        width: 16,
        height: 16,
        hotspot: Point::default(),
        rgba: [0, 0, 0, 255].repeat(256),
    };
    let button = |pressed| InputKind::Button {
        button: MouseButton::Left,
        pressed,
        at,
    };
    let key = InputKind::Key {
        label: "S".into(),
        modifiers: Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
        pressed: true,
    };
    let mut writer = Writer::create(path, &header)?;
    writer.write(&Entry::Pointer {
        at: Duration::ZERO,
        image: Some(Arc::new(image)),
    })?;
    let events = [
        (0, InputKind::PointerMoved(at)),
        (900, button(true)),
        (950, button(false)),
        (1000, key),
    ];
    for (millis, kind) in events {
        let at = Duration::from_millis(millis);
        writer.write(&Entry::Input(InputEvent { at, kind }))?;
    }
    writer.finish()
}

fn audio_packets(path: &Path) -> usize {
    let mut reader = mp4::Reader::new(File::open(path).unwrap()).unwrap();
    let fragments = std::iter::from_fn(|| reader.next_fragment().unwrap());
    fragments.map(|packets| packets.len()).sum()
}

#[test]
#[ignore = "needs a graphics card"]
fn a_drawn_recording_is_exported_with_its_effects() {
    let temporary = tempfile::tempdir().unwrap();
    // The result can be kept to look at it.
    let kept = std::env::var_os("FERROSHOT_E2E_DIR").map(PathBuf::from);
    let dir = kept.as_deref().unwrap_or(temporary.path());
    let video = dir.join("drawn.mp4");
    let output = dir.join("drawn_export.mp4");
    let mut settings = RecordingSettings::default();
    settings.keys.show = true;
    let request = ExportRequest {
        project: project::path_for(&video),
        video: video.clone(),
        output: output.clone(),
        settings,
    };
    let (events, _progress) = channel();
    com::on_com_thread(|| {
        write_video(&video)?;
        write_project(&request.project)?;
        export::run(&request, &events)
    })
    .unwrap();
    let length = |path: &Path| mp4::video_duration(File::open(path).unwrap()).unwrap();
    assert!(length(&video).abs_diff(time(51)) < Duration::from_millis(5));
    assert!(length(&output).abs_diff(length(&video)) < Duration::from_millis(40));
    assert_eq!(audio_packets(&output), audio_packets(&video));
    assert_eq!(audio_packets(&output), 6);
}
