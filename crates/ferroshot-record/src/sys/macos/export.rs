//! Burns the events of a layer-mode project into a new video. Audio is copied, not re-encoded.

use super::overlay::{Emitted, Painter};
use super::reader::{Frame, Reader};
use super::writer::{AudioFeed, VideoSpec, Writer};
use super::{hardware, objc};
use crate::effects::Renderer;
use crate::project::{Entry, Project};
use crate::{ExportRequest, RecordError, RecorderEvent, Rect, Result};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

/// Export gives up when the writer accepts nothing for this long.
const STALL: Duration = Duration::from_secs(30);

pub fn run(request: &ExportRequest, events: &Sender<RecorderEvent>) -> Result<()> {
    if same_file(&request.video, &request.output) {
        return Err(RecordError::Io(
            "the export would overwrite its source".into(),
        ));
    }
    let project = Project::read(&request.project)?;
    let mut reader = Reader::open(&request.video)?;
    let header = project.header;
    let spec = VideoSpec {
        width: header.width,
        height: header.height,
        fps: header.fps,
        hardware: hardware::available(header.width, header.height),
    };
    if !spec.hardware {
        let _ = events.send(RecorderEvent::SoftwareEncoder);
    }
    let feeds: Vec<_> = reader
        .audio
        .iter()
        .map(|track| AudioFeed::Copy(&track.format))
        .collect();
    let mut writer = Writer::create(&request.output, &spec, &feeds, false)?;
    let renderer = Renderer::new(
        request.settings.cursor,
        request.settings.keys,
        Rect::new(0, 0, header.width, header.height),
        header.scale,
    );
    let mut video = Video::new(
        &mut reader,
        Painter::new(Some(renderer)),
        project.entries.into(),
        Duration::from_secs(1) / header.fps.max(1),
    );
    let audio_done = vec![false; reader.audio.len()];
    pump_all(&mut writer, &mut reader, &mut video, audio_done, events)?;
    reader.check()?;
    let end = video.end;
    writer.finish(end, false)
}

fn same_file(a: &Path, b: &Path) -> bool {
    let resolve = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    resolve(a) == resolve(b)
}

/// Feeds video and audio in turns, as the writer asks for them.
fn pump_all(
    writer: &mut Writer,
    reader: &mut Reader,
    video: &mut Video,
    mut audio_done: Vec<bool>,
    events: &Sender<RecorderEvent>,
) -> Result<()> {
    let total = reader.duration.as_secs_f32().max(f32::EPSILON);
    let mut moved = Instant::now();
    let mut reported = 0.0;
    while !video.done || audio_done.contains(&false) {
        let mut progressed = objc::autoreleased(|| video.step(writer, reader))?;
        progressed |= objc::autoreleased(|| copy_audio(writer, reader, &mut audio_done))?;
        let fraction = (video.end.as_secs_f32() / total).min(1.0);
        if fraction - reported >= 0.01 {
            reported = fraction;
            let _ = events.send(RecorderEvent::ExportProgress(fraction));
        }
        if progressed {
            moved = Instant::now();
            continue;
        }
        if writer.failed() || moved.elapsed() > STALL {
            return Err(writer.error());
        }
        thread::sleep(Duration::from_millis(1));
    }
    let _ = events.send(RecorderEvent::ExportProgress(1.0));
    Ok(())
}

fn copy_audio(writer: &mut Writer, reader: &mut Reader, done: &mut [bool]) -> Result<bool> {
    let mut progressed = false;
    for (track, (audio, done)) in reader.audio.iter_mut().zip(done).enumerate() {
        while !*done && writer.audio_ready(track) {
            progressed = true;
            match audio.next() {
                Some(sample) => writer.append_audio(track, &sample)?,
                None => {
                    writer.end_audio(track);
                    *done = true;
                }
            }
        }
    }
    Ok(progressed)
}

/// Output frames are the source frames at their own times, plus one per frame interval while the
/// source holds still, so the effects keep moving.
struct Video {
    painter: Painter,
    entries: VecDeque<Entry>,
    interval: Duration,
    held: Option<Frame>,
    next: Option<Frame>,
    /// Time of the previous output frame.
    at: Option<Duration>,
    changed: bool,
    /// Where the video ends so far.
    end: Duration,
    done: bool,
}

impl Video {
    fn new(
        reader: &mut Reader,
        painter: Painter,
        entries: VecDeque<Entry>,
        interval: Duration,
    ) -> Self {
        Self {
            painter,
            entries,
            interval,
            held: None,
            next: reader.video.next(),
            at: None,
            changed: false,
            end: Duration::ZERO,
            done: false,
        }
    }

    /// Time of the next output frame, or `None` after the last source frame has run out.
    fn schedule(&self) -> Option<Duration> {
        let tick = self.at.map(|at| at + self.interval);
        match (&self.next, tick) {
            (Some((next, _)), Some(tick)) => Some((*next).min(tick)),
            (Some((next, _)), None) => Some(*next),
            (None, tick) => tick.filter(|tick| *tick < self.end),
        }
    }

    /// Writes one frame if the writer is ready for it.
    fn step(&mut self, writer: &mut Writer, reader: &mut Reader) -> Result<bool> {
        if self.done || !writer.video_ready() {
            return Ok(false);
        }
        let Some(at) = self.schedule() else {
            writer.end_video();
            self.done = true;
            return Ok(true);
        };
        if let Some((source, _)) = self.next.as_ref().filter(|(source, _)| *source <= at) {
            self.end = *source + self.interval;
            self.held = self.next.take();
            self.next = reader.video.next();
            self.changed = true;
        }
        self.apply_entries(at);
        let Some((_, buffer)) = &self.held else {
            return Ok(false);
        };
        if self.painter.emit(writer, buffer, at, self.changed)? == Emitted::Busy {
            return Ok(false);
        }
        self.changed = false;
        self.at = Some(at);
        Ok(true)
    }

    fn apply_entries(&mut self, until: Duration) {
        let Some(renderer) = self.painter.renderer.as_mut() else {
            return;
        };
        while self.entries.front().is_some_and(|e| time_of(e) <= until) {
            match self.entries.pop_front() {
                Some(Entry::Input(event)) => renderer.handle(&event),
                Some(Entry::Pointer { image, .. }) => renderer.set_pointer_image(image),
                None => {}
            }
        }
    }
}

fn time_of(entry: &Entry) -> Duration {
    match entry {
        Entry::Input(event) => event.at,
        Entry::Pointer { at, .. } => *at,
    }
}
