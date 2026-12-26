//! Screen recording: the backend contract and the pure code the backends share. No UI.

pub mod audio;
pub mod effects;
pub mod error;
pub mod input;
pub mod mp4;
pub mod project;
pub mod sys;
pub mod timeline;

pub use error::{Permission, RecordError, Result};
pub use ferroshot_core::geometry::{Point, Rect};
pub use ferroshot_core::settings::recording::RecordingSettings;
pub use input::{InputEvent, InputKind, Modifiers, MouseButton, PointerImage};
pub use timeline::Timeline;

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// [`ferroshot_core::geometry::Monitor::id`].
    Monitor(u32),
    /// Virtual desktop pixels. On Wayland the portal dialog picks the source and this crops it.
    Region(Rect),
    /// The monitor under the pointer when the recording starts, else the primary one.
    CurrentMonitor,
    ActiveWindow,
    /// The window under the pointer when the recording starts.
    WindowUnderCursor,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecordingRequest {
    pub target: Target,
    /// The MP4 file to create.
    pub output: PathBuf,
    pub settings: RecordingSettings,
    pub include_pointer: bool,
}

/// Burns the events of a layer-mode recording into a new video. The source files are not changed.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportRequest {
    pub video: PathBuf,
    pub project: PathBuf,
    pub output: PathBuf,
    /// The effect style applied by this export, which may differ from the one used while recording.
    pub settings: RecordingSettings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputAccess {
    Available,
    /// The OS has to grant a permission first.
    NeedsPermission,
    /// The user has to turn on `wayland_input_access`.
    NeedsOptIn,
    #[default]
    Unavailable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub hardware_encoder: bool,
    pub window_target: bool,
    pub input_events: InputAccess,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioKind {
    Microphone,
    /// What the computer plays.
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDevice {
    /// Stable across restarts; stored in the settings.
    pub id: String,
    pub name: String,
    pub kind: AudioKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RecorderEvent {
    Started,
    /// No hardware encoder could be used.
    SoftwareEncoder,
    /// Name of the audio device; its track continues as silence.
    DeviceLost(String),
    /// The settings ask for click effects or keys, but this session gets no input events.
    InputMissing(InputAccess),
    /// The pointer cannot be followed any more, so its effects stay away.
    PointerLost,
    /// Total number of frames dropped so far.
    DroppedFrames(u64),
    /// 0.0 to 1.0.
    ExportProgress(f32),
    /// The recording cannot continue. What was recorded is kept; `stop` still has to be called.
    Failed(RecordError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub path: PathBuf,
    /// Set for layer-mode recordings.
    pub project: Option<PathBuf>,
    /// Without the pauses.
    pub duration: Duration,
    pub frames: u64,
    pub dropped: u64,
}

pub trait RecorderBackend: Send + Sync {
    fn capabilities(&self) -> Capabilities;

    fn audio_devices(&self) -> Result<Vec<AudioDevice>>;

    /// Returns once capture is set up. A closed `events` receiver is not an error.
    fn start(
        &self,
        request: RecordingRequest,
        events: Sender<RecorderEvent>,
    ) -> Result<Box<dyn Recording>>;

    /// Blocks until the export is written, reporting [`RecorderEvent::ExportProgress`].
    fn export(&self, request: ExportRequest, events: Sender<RecorderEvent>) -> Result<()>;
}

/// A running recording.
pub trait Recording: Send {
    fn pause(&mut self);

    fn resume(&mut self);

    fn set_keys_visible(&mut self, visible: bool);

    /// Finalizes the file.
    fn stop(self: Box<Self>) -> Result<Summary>;
}

/// The recorder of the current OS.
pub fn default_backend() -> Box<dyn RecorderBackend> {
    Box::new(sys::Platform)
}
