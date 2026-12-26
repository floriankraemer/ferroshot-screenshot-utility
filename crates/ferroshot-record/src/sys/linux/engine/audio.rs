//! Captures the configured devices into the shared [`Mixer`] and feeds its tracks to the encoders.

use super::devices::{self, Found};
use super::shared::Shared;
use super::video::clock_time;
use super::{plugins, sink};
use crate::audio::{CHANNELS, InputFormat, Mixer, SAMPLE_RATE};
use crate::{RecorderEvent, Result};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::{AppSink, AppSinkCallbacks, AppSrc};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How far the mix lags behind, so that the samples of every device have arrived.
const LATENCY: Duration = Duration::from_millis(200);

type SharedMixer = Arc<Mutex<Mixer>>;

fn lock(mixer: &SharedMixer) -> MutexGuard<'_, Mixer> {
    mixer.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn mixer(settings: &crate::RecordingSettings) -> Mixer {
    Mixer::new(
        &settings.audio,
        settings.cursor.click_sound,
        settings.cursor.click_volume,
    )
}

/// The recorded devices as they are now. Without a list every device counts as lost.
pub fn found(settings: &crate::RecordingSettings) -> Vec<Found> {
    if settings.audio.devices.is_empty() {
        return Vec::new();
    }
    devices::list().unwrap_or_default()
}

/// The pipeline branches that encode the mixed tracks.
pub fn branches(count: usize, aac: &str) -> String {
    (0..count)
        .map(|track| {
            // Never blocks: a pipeline that broke would hang the recording. The encoder is many
            // times faster than the recording.
            format!(
                " appsrc name=track{track} is-live=true format=time block=false max-bytes=0 \
                 caps=audio/x-raw,format=F32LE,layout=interleaved,rate={SAMPLE_RATE},channels={CHANNELS} \
                 ! queue ! {aac} ! {end}",
                end = sink::audio(track)
            )
        })
        .collect()
}

struct Capture {
    pipeline: gst::Pipeline,
    device: usize,
    name: String,
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// Hands the samples of one buffer to the mixer.
fn push(sink: &AppSink, device: usize, mixer: &SharedMixer, shared: &Shared) -> Option<()> {
    let sample = sink.pull_sample().ok()?;
    let shape = sample.caps()?.structure(0)?;
    let format = InputFormat {
        sample_rate: u32::try_from(shape.get::<i32>("rate").ok()?).ok()?,
        channels: u16::try_from(shape.get::<i32>("channels").ok()?).ok()?,
    };
    let data = sample.buffer()?.map_readable().ok()?;
    let samples: Vec<f32> = data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect();
    let per_second = f64::from(format.sample_rate) * f64::from(format.channels.max(1));
    let length = Duration::from_secs_f64(samples.len() as f64 / per_second.max(1.0));
    // The buffer ends now, so it started its own length ago.
    let at = shared.position_ago(length)?;
    lock(mixer).push(device, format, at, &samples);
    Some(())
}

fn capture(
    found: &Found,
    device: usize,
    mixer: &SharedMixer,
    shared: &Arc<Shared>,
) -> Result<Capture> {
    let caps = gst::Caps::builder("audio/x-raw")
        .field("format", "F32LE")
        .field("layout", "interleaved")
        .build();
    let sink = AppSink::builder().caps(&caps).sync(false).build();
    let (mixer, shared) = (mixer.clone(), shared.clone());
    let callbacks = AppSinkCallbacks::builder()
        .new_sample(move |sink| {
            // A buffer from before the first frame or from a pause is discarded.
            let _ = push(sink, device, &mixer, &shared);
            Ok(gst::FlowSuccess::Ok)
        })
        .build();
    sink.set_callbacks(callbacks);
    let source = found.source()?;
    let convert = gst::ElementFactory::make("audioconvert")
        .build()
        .map_err(plugins::backend)?;
    let pipeline = gst::Pipeline::new();
    let chain = [&source, &convert, sink.upcast_ref()];
    pipeline.add_many(chain).map_err(plugins::backend)?;
    gst::Element::link_many(chain).map_err(plugins::backend)?;
    let capture = Capture {
        pipeline,
        device,
        name: found.info.name.clone(),
    };
    capture
        .pipeline
        .set_state(gst::State::Playing)
        .map_err(plugins::backend)?;
    Ok(capture)
}

/// The audio side of one recording.
pub struct Audio {
    mixer: SharedMixer,
    captures: Vec<Capture>,
    tracks: Vec<AppSrc>,
    /// Frames pushed to each track.
    written: u64,
}

fn time(frames: u64) -> Duration {
    Duration::from_nanos(frames * 1_000_000_000 / u64::from(SAMPLE_RATE))
}

fn buffer(samples: &[f32], at: Duration, length: Duration) -> gst::Buffer {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut buffer = gst::Buffer::from_mut_slice(bytes);
    if let Some(buffer) = buffer.get_mut() {
        buffer.set_pts(clock_time(at));
        buffer.set_duration(clock_time(length));
    }
    buffer
}

impl Audio {
    /// Starts the captures. A device that cannot be opened is silent and reported.
    pub fn start(
        mixer: Mixer,
        found: &[Found],
        pipeline: &gst::Pipeline,
        shared: &Arc<Shared>,
    ) -> Result<Self> {
        let tracks = (0..mixer.tracks().len())
            .map(|track| {
                plugins::element(pipeline, &format!("track{track}"))?
                    .downcast::<AppSrc>()
                    .map_err(|_| plugins::backend("an audio track is not an appsrc"))
            })
            .collect::<Result<Vec<_>>>()?;
        let mixer = Arc::new(Mutex::new(mixer));
        let wanted = &shared.settings().audio.devices;
        let mut captures = Vec::new();
        for (index, source) in wanted.iter().enumerate() {
            let device = found.iter().find(|f| f.info.id == source.id);
            let started = device.map(|f| capture(f, index, &mixer, shared));
            match started {
                Some(Ok(capture)) => captures.push(capture),
                _ => {
                    lock(&mixer).device_lost(index);
                    let name = device.map_or(&source.id, |f| &f.info.name);
                    shared.send(RecorderEvent::DeviceLost(name.clone()));
                }
            }
        }
        Ok(Self {
            mixer,
            captures,
            tracks,
            written: 0,
        })
    }

    fn push_tracks(&mut self, until: Duration) {
        loop {
            let Some(pieces) = lock(&self.mixer).mix(until) else {
                break;
            };
            let frames = pieces.first().map_or(0, |b| b.len() / CHANNELS) as u64;
            for (track, samples) in self.tracks.iter().zip(pieces) {
                // Fails only while the pipeline shuts down.
                let _ = track.push_buffer(buffer(&samples, time(self.written), time(frames)));
            }
            self.written += frames;
        }
    }

    /// Devices whose capture failed become silence.
    fn drop_lost(&mut self, shared: &Shared) {
        self.captures.retain(|capture| {
            let failed = capture
                .pipeline
                .bus()
                .and_then(|bus| bus.pop_filtered(&[gst::MessageType::Error]))
                .is_some();
            if failed {
                lock(&self.mixer).device_lost(capture.device);
                shared.send(RecorderEvent::DeviceLost(capture.name.clone()));
            }
            !failed
        });
    }

    pub fn pump(&mut self, shared: &Shared) {
        self.drop_lost(shared);
        self.take_clicks(shared);
        if let Some(now) = shared.position() {
            self.push_tracks(now.saturating_sub(LATENCY));
        }
    }

    fn take_clicks(&self, shared: &Shared) {
        for at in shared.take_clicks() {
            lock(&self.mixer).click(at);
        }
    }

    /// Writes the rest of the audio up to `end` and closes the tracks.
    pub fn finish(mut self, shared: &Shared, end: Duration) {
        self.captures.clear();
        self.take_clicks(shared);
        self.push_tracks(end);
        for track in &self.tracks {
            let _ = track.end_of_stream();
        }
    }
}
