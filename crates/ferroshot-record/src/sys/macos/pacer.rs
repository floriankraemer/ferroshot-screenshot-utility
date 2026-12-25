//! The writing thread. Once per frame interval it takes the latest screen frame and the events,
//! draws the effects and appends video and audio; nothing else touches the writer.

use super::audio_out::AudioOut;
use super::clock;
use super::inputs::Inputs;
use super::mic::Mic;
use super::objc;
use super::overlay::{Emitted, Painter};
use super::screen::Screen;
use super::shared::Shared;
use super::writer::Writer;
use crate::{RecorderEvent, Result, Summary};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

/// Audio is mixed this far behind the present, so late buffers of every device still arrive.
const AUDIO_LATENCY: Duration = Duration::from_millis(200);
const CHECK_EVERY: Duration = Duration::from_millis(200);

pub struct Pacer {
    pub shared: Arc<Shared>,
    pub screen: Screen,
    pub mics: Vec<Mic>,
    pub inputs: Inputs,
    pub writer: Writer,
    pub painter: Painter,
    pub audio: AudioOut,
    pub interval: Duration,
    pub output: PathBuf,
    pub project: Option<PathBuf>,
}

#[derive(Default)]
struct Progress {
    /// Serial of the screen frame written last.
    serial: Option<u64>,
    frames: u64,
    dropped: u64,
    reported: u64,
}

impl Pacer {
    pub fn run(mut self) -> Result<Summary> {
        let mut progress = Progress::default();
        let mut next = Instant::now();
        let mut check: Option<Instant> = None;
        while !self.shared.stopping.load(Ordering::Relaxed) {
            if check.is_none_or(|last| last.elapsed() >= CHECK_EVERY) {
                check = Some(Instant::now());
                self.check(&mut progress);
            }
            if let Err(error) = objc::autoreleased(|| self.tick(&mut progress)) {
                self.shared.fail(error);
            }
            next = (next + self.interval).max(Instant::now());
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
        objc::autoreleased(|| self.finish(progress))
    }

    fn tick(&mut self, progress: &mut Progress) -> Result<()> {
        let position = self.shared.timeline().position(clock::now());
        self.inputs
            .drain(&self.shared, self.painter.renderer.as_mut(), position)?;
        // Nothing is written while paused, nor after the writer failed.
        let Some(position) = position.filter(|_| !self.writer.failed()) else {
            return Ok(());
        };
        self.video(progress, position, false)?;
        let until = position.saturating_sub(AUDIO_LATENCY);
        self.audio.advance(&self.shared, &mut self.writer, until)
    }

    /// Writes the latest screen frame as of `position`; `force` writes it even if nothing changed.
    fn video(&mut self, progress: &mut Progress, position: Duration, force: bool) -> Result<()> {
        // Cloned out, so the capture callback never waits for the drawing.
        let latest = self
            .shared
            .frame()
            .as_ref()
            .map(|f| (f.buffer.0.clone(), f.stamp, f.serial));
        let Some((buffer, stamp, serial)) = latest else {
            return Ok(());
        };
        let fresh = progress.serial != Some(serial);
        let last = self.painter.last();
        let captured = self.shared.timeline().position(stamp);
        let at = captured
            .filter(|at| fresh && !force && last.is_none_or(|last| *at > last))
            .unwrap_or(position);
        match self
            .painter
            .emit(&mut self.writer, &buffer, at, fresh || force)?
        {
            Emitted::Written => {
                progress.serial = Some(serial);
                progress.frames += 1;
            }
            Emitted::Busy => progress.dropped += 1,
            Emitted::Unchanged => {}
        }
        Ok(())
    }

    fn check(&mut self, progress: &mut Progress) {
        if self.writer.failed() {
            self.shared.fail(self.writer.error());
        }
        self.mics.retain(|mic| {
            let connected = mic.connected();
            if !connected {
                self.shared.mixer().device_lost(mic.index);
                self.shared.send(RecorderEvent::DeviceLost(mic.name()));
            }
            connected
        });
        let position = self.shared.timeline().position(clock::now());
        if let Some(Err(error)) = position.map(|at| self.inputs.poll(at)) {
            self.shared.fail(error);
        }
        if progress.dropped > progress.reported {
            progress.reported = progress.dropped;
            self.shared
                .send(RecorderEvent::DroppedFrames(progress.dropped));
        }
    }

    /// Stops the sources, writes the rest and closes the files.
    fn finish(mut self, mut progress: Progress) -> Result<Summary> {
        self.screen.stop();
        self.mics.clear();
        self.inputs.tap = None;
        let now = clock::now();
        let duration = {
            let mut timeline = self.shared.timeline();
            timeline.resume(now);
            timeline.position(now).unwrap_or_default()
        };
        // The video is finalised even if the tail cannot be written.
        let tail = self.write_tail(&mut progress, duration);
        let log = self.inputs.log.take().map(|log| log.writer.finish());
        self.writer.finish(duration, true)?;
        tail?;
        log.transpose()?;
        Ok(Summary {
            path: self.output,
            project: self.project,
            duration,
            frames: progress.frames,
            dropped: progress.dropped,
        })
    }

    /// The events, the frame and the audio that are still due.
    fn write_tail(&mut self, progress: &mut Progress, duration: Duration) -> Result<()> {
        self.inputs
            .drain(&self.shared, self.painter.renderer.as_mut(), Some(duration))?;
        self.inputs.release_keys(self.painter.renderer.as_mut())?;
        if self.writer.failed() {
            return Ok(());
        }
        self.last_frame(progress, duration)?;
        self.audio
            .advance(&self.shared, &mut self.writer, duration)?;
        self.audio.flush(&mut self.writer)
    }

    /// A still screen delivers no frames, so the last one is repeated to reach the full length.
    fn last_frame(&mut self, progress: &mut Progress, duration: Duration) -> Result<()> {
        let end = duration.saturating_sub(self.interval);
        let deadline = Instant::now() + Duration::from_secs(1);
        while !self.writer.video_ready() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        self.video(progress, end, true)
    }
}
