//! The audio thread: pulls the devices, mixes, encodes to AAC and writes into the muxer.

mod aac;
mod devices;
mod wasapi;

pub(super) use devices::list;

use super::com::{self, ComGuard};
use super::mux::Muxer;
use super::shared::Shared;
use crate::audio::{CHANNELS, InputFormat, Mixer, SAMPLE_RATE, Track};
use crate::mp4::AudioConfig;
use crate::{AudioDevice, RecordError, RecorderEvent, Result};
use aac::Aac;
use ferroshot_core::settings::recording::AudioSource;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;
use wasapi::Stream;

const POLL: Duration = Duration::from_millis(10);
/// How far mixing lags behind, so that slow devices have delivered their samples.
const LATENCY: Duration = Duration::from_millis(200);

enum Message {
    Click(Duration),
    /// Mix up to this recording time and end.
    Finish(Duration),
}

/// Handle of the running audio thread.
pub(super) struct AudioThread {
    messages: SyncSender<Message>,
    thread: JoinHandle<Result<()>>,
}

pub(super) struct Setup {
    pub devices: Vec<AudioSource>,
    pub mixer: Mixer,
    pub muxer: Muxer,
    pub shared: Arc<Shared>,
    pub events: Sender<RecorderEvent>,
}

/// The MP4 track of each mixer track.
pub(super) fn track_configs(
    mixer: &Mixer,
    sources: &[AudioSource],
    devices: &[AudioDevice],
) -> Vec<AudioConfig> {
    let name_of = |index: usize| {
        let id = sources
            .get(index)
            .map(|s| s.id.as_str())
            .unwrap_or_default();
        let found = devices.iter().find(|d| d.id == id);
        found.map_or_else(|| format!("Device {}", index + 1), |d| d.name.clone())
    };
    let config = |track: &Track| AudioConfig {
        sample_rate: SAMPLE_RATE,
        channels: CHANNELS as u16,
        name: match *track {
            Track::Mixed => "Audio".into(),
            Track::Device(index) => name_of(index),
            Track::Clicks => "Clicks".into(),
        },
    };
    mixer.tracks().iter().map(config).collect()
}

impl AudioThread {
    /// Returns once the devices are open.
    pub(super) fn start(setup: Setup) -> Result<Self> {
        let (messages, inbox) = sync_channel(256);
        let (ready, started) = sync_channel(1);
        let thread = std::thread::spawn(move || run(setup, &inbox, &ready));
        match started.recv() {
            Ok(()) => Ok(Self { messages, thread }),
            Err(_) => Err(join(thread)
                .err()
                .unwrap_or_else(|| failed("audio did not start"))),
        }
    }

    pub(super) fn click(&self, at: Duration) {
        // A full queue means hundreds of clicks are waiting; one more would not be heard.
        let _ = self.messages.try_send(Message::Click(at));
    }

    pub(super) fn finish(self, length: Duration) -> Result<()> {
        // A closed channel means the thread already failed; joining reports why.
        let _ = self.messages.send(Message::Finish(length));
        join(self.thread)
    }
}

fn join(thread: JoinHandle<Result<()>>) -> Result<()> {
    thread
        .join()
        .unwrap_or_else(|_| Err(failed("the audio thread panicked")))
}

fn failed(why: &str) -> RecordError {
    RecordError::Backend(why.into())
}

/// The name of a device that may be gone, falling back to its id.
fn display_name(id: &str) -> String {
    let found = list()
        .ok()
        .and_then(|all| all.into_iter().find(|d| d.id == id));
    found.map_or_else(|| id.to_string(), |d| d.name)
}

struct Worker {
    setup: Setup,
    streams: Vec<Option<Stream>>,
    encoders: Vec<Aac>,
}

fn run(setup: Setup, inbox: &Receiver<Message>, ready: &SyncSender<()>) -> Result<()> {
    let _com = ComGuard::new()?;
    com::use_physical_pixels();
    let mut worker = Worker::open(setup)?;
    let _ = ready.send(());
    let result = worker.serve(inbox);
    if let Err(err) = &result {
        let _ = worker.setup.events.send(RecorderEvent::Failed(err.clone()));
    }
    result
}

impl Worker {
    fn open(mut setup: Setup) -> Result<Self> {
        let encoders = setup
            .mixer
            .tracks()
            .iter()
            .map(|_| Aac::new())
            .collect::<Result<_>>()?;
        let mut streams = Vec::new();
        for (index, source) in setup.devices.iter().enumerate() {
            let stream = Stream::open(&source.id).ok();
            if stream.is_none() {
                setup.mixer.device_lost(index);
                let lost = RecorderEvent::DeviceLost(display_name(&source.id));
                let _ = setup.events.send(lost);
            }
            streams.push(stream);
        }
        Ok(Self {
            setup,
            streams,
            encoders,
        })
    }

    fn serve(&mut self, inbox: &Receiver<Message>) -> Result<()> {
        loop {
            match inbox.recv_timeout(POLL) {
                Ok(Message::Click(at)) => self.setup.mixer.click(at),
                Ok(Message::Finish(length)) => return self.finish(length),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
            self.pull();
            let (paused, length) = {
                let clock = self.setup.shared.clock();
                (clock.is_paused(), clock.length())
            };
            if !paused {
                self.encode(length.saturating_sub(LATENCY))?;
            }
        }
    }

    fn pull(&mut self) {
        for index in 0..self.streams.len() {
            self.pull_device(index);
        }
    }

    fn pull_device(&mut self, index: usize) {
        let Some(stream) = &self.streams[index] else {
            return;
        };
        let format = InputFormat {
            sample_rate: SAMPLE_RATE,
            channels: CHANNELS as u16,
        };
        let (shared, mixer) = (&self.setup.shared, &mut self.setup.mixer);
        let read = stream.read(|stamp, samples| {
            if let Some(at) = shared.clock().position(stamp) {
                mixer.push(index, format, at, samples);
            }
        });
        if read.is_err() {
            self.lose(index);
        }
    }

    fn lose(&mut self, index: usize) {
        self.streams[index] = None;
        self.setup.mixer.device_lost(index);
        let name = display_name(&self.setup.devices[index].id);
        let _ = self.setup.events.send(RecorderEvent::DeviceLost(name));
    }

    fn encode(&mut self, until: Duration) -> Result<()> {
        let tracks = self.setup.mixer.mix(until);
        for (index, (samples, encoder)) in tracks.iter().zip(&mut self.encoders).enumerate() {
            let muxer = &self.setup.muxer;
            encoder.encode(samples, |frame, pts| muxer.write_audio(index, frame, pts))?;
        }
        Ok(())
    }

    fn finish(&mut self, length: Duration) -> Result<()> {
        self.pull();
        self.encode(length)?;
        for (index, encoder) in self.encoders.iter_mut().enumerate() {
            let muxer = &self.setup.muxer;
            encoder.drain(|frame, pts| muxer.write_audio(index, frame, pts))?;
        }
        Ok(())
    }
}
