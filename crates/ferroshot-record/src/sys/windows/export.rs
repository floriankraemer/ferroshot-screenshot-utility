//! Burns the events of a layer-mode recording into a new video, through the same decoder device,
//! effects and encoder. Audio packets are copied unchanged.

use super::compose;
use super::convert::{Converter, Direction};
use super::d3d::Gpu;
use super::decoder::{Decoded, Decoder};
use super::encoder::{Config, Packet};
use super::mft;
use super::mux::Muxer;
use super::pipeline::Pipeline;
use crate::effects::{Renderer, Sprite};
use crate::mp4::{self, VideoConfig};
use crate::project::{Entry, Header, Project};
use crate::{ExportRequest, RecordError, RecorderEvent, Result};
use ferroshot_core::geometry::Rect;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::Duration;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

const HEARTBEAT: Duration = Duration::from_millis(500);

pub(super) fn run(request: &ExportRequest, events: &Sender<RecorderEvent>) -> Result<()> {
    if request.output == request.video || request.output == request.project {
        return Err(RecordError::Unsupported(
            "exporting over a file of the recording".into(),
        ));
    }
    let partial = request.output.with_extension("mp4.part");
    let written = write(request, &partial, events)
        .and_then(|()| Ok(std::fs::rename(&partial, &request.output)?));
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written
}

/// The effects over time, replayed from the project file.
struct Replay {
    renderer: Renderer,
    entries: std::iter::Peekable<std::vec::IntoIter<Entry>>,
}

impl Replay {
    fn new(request: &ExportRequest, header: Header, entries: Vec<Entry>) -> Self {
        let settings = &request.settings;
        let frame = Rect::new(0, 0, header.width, header.height);
        let renderer = Renderer::new(settings.cursor, settings.keys, frame, header.scale);
        Self {
            renderer,
            entries: entries.into_iter().peekable(),
        }
    }

    fn sprites(&mut self, at: Duration) -> Vec<Sprite> {
        let due = |entry: &Entry| match entry {
            Entry::Input(event) => event.at <= at,
            Entry::Pointer { at: changed, .. } => *changed <= at,
        };
        while let Some(entry) = self.entries.next_if(due) {
            match entry {
                Entry::Input(event) => self.renderer.handle(&event),
                Entry::Pointer { image, .. } => self.renderer.set_pointer_image(image),
            }
        }
        self.renderer.sprites(at)
    }
}

struct AudioCopy {
    reader: mp4::Reader<BufReader<File>>,
    until: Duration,
}

impl AudioCopy {
    fn copy_up_to(&mut self, at: Duration, muxer: &Muxer) -> Result<()> {
        while self.until <= at {
            let Some(packets) = self.reader.next_fragment()? else {
                self.until = Duration::MAX;
                return Ok(());
            };
            for packet in packets {
                muxer.write_audio(packet.track, &packet.data, packet.pts)?;
                self.until = self.until.max(packet.pts);
            }
        }
        Ok(())
    }
}

/// The decoded video as the source of the pipeline.
struct Frames {
    decoder: Decoder,
    next: Option<Decoded>,
    to_bgra: Converter,
    bgra: ID3D11Texture2D,
    size: (u32, u32),
}

impl Frames {
    fn open(gpu: &Gpu, path: &Path, header: Header) -> Result<Self> {
        let size = (header.width, header.height);
        let mut decoder = Decoder::open(gpu, path)?;
        let next = decoder.read()?;
        Ok(Self {
            decoder,
            next,
            to_bgra: Converter::new(gpu, size.0, size.1, Direction::Nv12ToBgra)?,
            bgra: gpu.texture(size.0, size.1, DXGI_FORMAT_B8G8R8A8_UNORM)?,
            size,
        })
    }

    /// Makes the frame shown at `at` the source; `true` if it is a new one.
    fn advance(&mut self, at: Duration, pipeline: &mut Pipeline) -> Result<bool> {
        let mut newest = None;
        while let Some(frame) = self.next.take_if(|frame| frame.pts <= at) {
            newest = Some(frame);
            self.next = self.decoder.read()?;
        }
        let Some(frame) = newest else {
            return Ok(false);
        };
        let (texture, slice) = mft::texture_of(&frame.sample)?;
        self.to_bgra.convert((&texture, slice), (&self.bgra, 0))?;
        pipeline
            .compositor
            .set_source(&self.bgra, (0, 0, self.size.0, self.size.1))?;
        Ok(true)
    }
}

struct Export {
    frames: Frames,
    pipeline: Pipeline,
    replay: Replay,
    audio: AudioCopy,
    muxer: Muxer,
    packets: Vec<Packet>,
    shown: Vec<Sprite>,
    last: Option<Duration>,
}

impl Export {
    fn open(request: &ExportRequest, output: &Path) -> Result<(Self, Header)> {
        let Project { header, entries } = Project::read(&request.project)?;
        let gpu = Gpu::new()?;
        let config = Config {
            width: header.width,
            height: header.height,
            fps: header.fps,
        };
        let reader = mp4::Reader::new(BufReader::new(File::open(&request.video)?))?;
        let video = VideoConfig {
            width: header.width,
            height: header.height,
            fps: header.fps,
        };
        let export = Self {
            frames: Frames::open(&gpu, &request.video, header)?,
            pipeline: Pipeline::new(&gpu, config)?,
            replay: Replay::new(request, header, entries),
            muxer: Muxer::create(output, video, reader.tracks().to_vec())?,
            audio: AudioCopy {
                reader,
                until: Duration::ZERO,
            },
            packets: Vec::new(),
            shown: Vec::new(),
            last: None,
        };
        Ok((export, header))
    }

    /// Encodes the picture at `at` if it differs from the previous one or `force` is set.
    fn frame(&mut self, at: Duration, interval: Duration, force: bool) -> Result<()> {
        // Half an interval of tolerance: time stamps are rounded to the container's clock.
        let new = self.frames.advance(at + interval / 2, &mut self.pipeline)?;
        let sprites = self.replay.sprites(at);
        let due = self.last.is_none_or(|last| at >= last + HEARTBEAT);
        if !(force || new || due || !compose::same(&sprites, &self.shown)) {
            return Ok(());
        }
        // An export has no deadline: wait for the encoder instead of dropping.
        while !self.pipeline.emit(&sprites, at, &mut self.packets)? {
            std::thread::sleep(Duration::from_millis(1));
        }
        self.shown = sprites;
        self.last = Some(at);
        self.audio.copy_up_to(at, &self.muxer)?;
        self.muxer.write_video(&mut self.packets)
    }

    fn finish(mut self) -> Result<()> {
        self.pipeline.encoder.drain(&mut self.packets)?;
        self.muxer.write_video(&mut self.packets)?;
        while self.audio.until < Duration::MAX {
            self.audio.copy_up_to(self.audio.until, &self.muxer)?;
        }
        self.muxer.finish()
    }
}

fn write(request: &ExportRequest, output: &Path, events: &Sender<RecorderEvent>) -> Result<()> {
    let duration = mp4::video_duration(BufReader::new(File::open(&request.video)?))?;
    let (mut export, header) = Export::open(request, output)?;
    let interval = Duration::from_secs(1) / header.fps.max(1);
    let total = (duration.as_nanos() / interval.as_nanos()).max(1) as u32;
    let mut reported = 0;
    for index in 0..total {
        export.frame(interval * index, interval, index + 1 == total)?;
        let percent = u64::from(index + 1) * 100 / u64::from(total);
        if percent > reported {
            reported = percent;
            let _ = events.send(RecorderEvent::ExportProgress(percent as f32 / 100.0));
        }
    }
    export.finish()
}
