//! The handle of a running recording and the thread behind it.

use super::clock::RecordingClock;
use super::com::{self, ComGuard};
use super::shared::Shared;
use super::video::Video;
use crate::{RecordError, RecorderEvent, Recording, RecordingRequest, Result, Summary};
use std::sync::Arc;
use std::sync::mpsc::{Sender, SyncSender, sync_channel};
use std::thread::JoinHandle;

pub(super) struct Session {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<Option<Result<Summary>>>>,
}

pub(super) fn start(request: RecordingRequest, events: Sender<RecorderEvent>) -> Result<Session> {
    let shared = Arc::new(Shared::new());
    let (ready, started) = sync_channel(1);
    let owned = shared.clone();
    let thread = std::thread::spawn(move || run(&request, owned, events, &ready));
    started
        .recv()
        .map_err(|_| RecordError::Backend("the recorder did not start".into()))??;
    Ok(Session {
        shared,
        thread: Some(thread),
    })
}

/// `None` when the start failed, which is reported through `ready`.
fn run(
    request: &RecordingRequest,
    shared: Arc<Shared>,
    events: Sender<RecorderEvent>,
    ready: &SyncSender<Result<()>>,
) -> Option<Result<Summary>> {
    let setup = ComGuard::new().and_then(|com| {
        com::use_physical_pixels();
        Video::open(request, shared.clone(), events.clone()).map(|video| (video, com))
    });
    // The tuple order makes the video drop before COM shuts down.
    let (video, _com) = match setup {
        Ok(setup) => setup,
        Err(err) => {
            let _ = ready.send(Err(err));
            return None;
        }
    };
    *shared.clock() = RecordingClock::start();
    let _ = events.send(RecorderEvent::Started);
    let _ = ready.send(Ok(()));
    Some(video.run())
}

impl Session {
    fn end(&mut self) -> Result<Summary> {
        self.shared.request_stop();
        let failed = || RecordError::Backend("the recording thread failed".into());
        let thread = self.thread.take().ok_or_else(failed)?;
        thread.join().map_err(|_| failed())?.ok_or_else(failed)?
    }
}

impl Recording for Session {
    fn pause(&mut self) {
        self.shared.clock().pause();
    }

    fn resume(&mut self) {
        self.shared.clock().resume();
    }

    fn set_keys_visible(&mut self, visible: bool) {
        self.shared.set_keys_visible(visible);
    }

    fn stop(mut self: Box<Self>) -> Result<Summary> {
        self.end()
    }
}

/// A dropped recording is still finalized.
impl Drop for Session {
    fn drop(&mut self) {
        if self.thread.is_some() {
            let _ = self.end();
        }
    }
}
