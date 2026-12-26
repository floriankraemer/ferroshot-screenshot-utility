//! The phases of a recording and what each of them knows.

use crate::workflow::HIDE_SETTLE;
use ferroshot_record::{RecorderEvent, Recording, Target};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordingState {
    Idle,
    CountingDown,
    Starting,
    Recording,
    Paused,
    Saving,
    Exporting,
}

pub struct Countdown {
    pub target: Target,
    pub remaining: Duration,
    pub last_tick: Duration,
}

pub struct Live {
    pub recording: Box<dyn Recording>,
    pub events: Receiver<RecorderEvent>,
    /// Recorded time up to the last pause.
    pub banked: Duration,
    /// `None` while paused.
    pub running_since: Option<Duration>,
    pub keys_visible: bool,
}

impl Live {
    pub fn toggle_pause(&mut self, now: Duration) {
        match self.running_since.take() {
            Some(since) => {
                self.banked += now.saturating_sub(since);
                self.recording.pause();
            }
            None => {
                self.running_since = Some(now);
                self.recording.resume();
            }
        }
    }

    pub fn elapsed(&self, now: Duration) -> Duration {
        let running = self.running_since.map(|since| now.saturating_sub(since));
        self.banked + running.unwrap_or_default()
    }
}

#[derive(Default)]
pub enum Phase {
    #[default]
    Idle,
    CountingDown(Countdown),
    Starting(Receiver<RecorderEvent>),
    Live(Live),
    Saving(Receiver<RecorderEvent>),
    Exporting {
        events: Receiver<RecorderEvent>,
        progress: f32,
        /// Removed after a successful export, only when the user asked for it.
        delete: Option<PathBuf>,
    },
}

impl Phase {
    pub fn state(&self) -> RecordingState {
        match self {
            Self::Idle => RecordingState::Idle,
            Self::CountingDown(_) => RecordingState::CountingDown,
            Self::Starting(_) => RecordingState::Starting,
            Self::Live(live) if live.running_since.is_some() => RecordingState::Recording,
            Self::Live(_) => RecordingState::Paused,
            Self::Saving(_) => RecordingState::Saving,
            Self::Exporting { .. } => RecordingState::Exporting,
        }
    }

    pub fn wants_window_out_of_the_way(&self) -> bool {
        match self {
            Self::CountingDown(countdown) => countdown.remaining <= HIDE_SETTLE,
            Self::Starting(_) | Self::Live(_) => true,
            _ => false,
        }
    }
}
