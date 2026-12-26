//! The blocking calls into the recorder, each on its own thread. Results come back on a channel.

use super::open::{self, OpenError, Opened};
use ferroshot_record::{
    AudioDevice, Capabilities, ExportRequest, RecorderBackend, RecorderEvent, Recording,
    RecordingRequest, Result, Summary, project,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;

pub enum Finished {
    Started {
        generation: u64,
        result: Result<Box<dyn Recording>>,
    },
    Stopped(Result<Summary>),
    Exported(Result<PathBuf>),
    Devices(Result<Vec<AudioDevice>>),
    Capabilities(Capabilities),
    Opened(std::result::Result<Opened, OpenError>),
}

#[derive(Clone)]
pub struct Worker {
    pub backend: Arc<dyn RecorderBackend>,
    pub results: Sender<Finished>,
}

impl Worker {
    fn run(&self, job: impl FnOnce(&dyn RecorderBackend) -> Finished + Send + 'static) {
        let worker = self.clone();
        std::thread::spawn(move || {
            // A closed receiver means the session is gone.
            let _ = worker.results.send(job(worker.backend.as_ref()));
        });
    }

    /// May block on a permission dialog.
    pub fn start(&self, generation: u64, request: RecordingRequest, events: Sender<RecorderEvent>) {
        self.run(move |backend| Finished::Started {
            generation,
            result: backend.start(request, events),
        });
    }

    pub fn export(&self, request: ExportRequest, events: Sender<RecorderEvent>) {
        self.run(move |backend| {
            let output = request.output.clone();
            Finished::Exported(backend.export(request, events).map(|()| output))
        });
    }

    pub fn devices(&self) {
        self.run(|backend| Finished::Devices(backend.audio_devices()));
    }

    pub fn capabilities(&self) {
        self.run(|backend| Finished::Capabilities(backend.capabilities()));
    }

    pub fn open(&self, project: PathBuf) {
        self.run(|_| Finished::Opened(open::open(project)));
    }

    /// Finalizes the file. The handle lets a quitting application wait for it.
    pub fn stop(&self, recording: Box<dyn Recording>) -> JoinHandle<()> {
        let results = self.results.clone();
        std::thread::spawn(move || {
            let _ = results.send(Finished::Stopped(recording.stop()));
        })
    }
}

/// Stops a recording that started after the user had called it off, and removes its files.
pub fn discard(recording: Box<dyn Recording>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let summary = match recording.stop() {
            Ok(summary) => summary,
            Err(err) => return log::warn!("cannot stop a cancelled recording: {err}"),
        };
        let project = project::path_for(&summary.path);
        for file in [summary.path, project] {
            let _ = std::fs::remove_file(file);
        }
    })
}
