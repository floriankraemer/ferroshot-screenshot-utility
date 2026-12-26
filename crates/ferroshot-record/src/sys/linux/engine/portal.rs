//! Wayland: the ScreenCast portal picks what is recorded and hands out a PipeWire stream.

use super::area::{Logical, Mapping};
use super::shared::Shared;
use super::{plugins, pw_cursor};
use crate::{Permission, Point, RecordError, RecordingRequest, Rect, Result, Target};
use ashpd::desktop::screencast::{
    CursorMode, OpenPipeWireRemoteOptions, Screencast, SelectSourcesOptions, SourceType,
    StartCastOptions,
};
use ashpd::desktop::{PersistMode, ResponseError, Session};
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;

pub struct Cast {
    session: Session<Screencast>,
    /// Read by `pipewiresrc`, which does not take ownership.
    video: OwnedFd,
    cursor: Option<OwnedFd>,
    node: u32,
    logical: Option<Logical>,
    region: Option<Rect>,
    window: bool,
    metadata: bool,
}

fn portal_error(error: ashpd::Error) -> RecordError {
    match error {
        ashpd::Error::Response(ResponseError::Cancelled) => {
            RecordError::PermissionDenied(Permission::ScreenShare)
        }
        ashpd::Error::PortalNotFound(_) => {
            RecordError::Unsupported("the desktop has no ScreenCast portal".into())
        }
        other => plugins::backend(other),
    }
}

/// Metadata keeps the pointer out of the video and reports where it is. Without it the pointer is
/// either part of the video or absent, and nothing can follow it.
fn cursor_mode(available: CursorMode, include_pointer: bool) -> CursorMode {
    if available.contains(CursorMode::METADATA) {
        return CursorMode::METADATA;
    }
    if include_pointer && available.contains(CursorMode::EMBEDDED) {
        return CursorMode::EMBEDDED;
    }
    CursorMode::HIDDEN
}

/// One token per kind of target, so that picking another target asks again.
fn token_path(target: Target) -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))?;
    let key = match target {
        Target::Monitor(id) => format!("monitor-{id}"),
        Target::Region(_) => "region".into(),
        Target::ActiveWindow => "window".into(),
    };
    Some(
        state
            .join("ferroshot")
            .join(format!("screencast-{key}.token")),
    )
}

fn save_token(path: &Path, token: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(token.as_bytes())
}

struct Picked {
    session: Session<Screencast>,
    portal: Screencast,
    node: u32,
    logical: Option<Logical>,
    metadata: bool,
}

async fn pick(request: &RecordingRequest) -> ashpd::Result<Picked> {
    let portal = Screencast::new().await?;
    let session = portal.create_session(Default::default()).await?;
    let mode = cursor_mode(
        portal.available_cursor_modes().await?,
        request.include_pointer,
    );
    let source = match request.target {
        Target::ActiveWindow => SourceType::WINDOW,
        _ => SourceType::MONITOR,
    };
    // Without a path the portal asks each time.
    let path = token_path(request.target).filter(|_| request.settings.wayland_remember_screen);
    let token = path.as_ref().and_then(|p| fs::read_to_string(p).ok());
    let persist = match path {
        Some(_) => PersistMode::ExplicitlyRevoked,
        None => PersistMode::DoNot,
    };
    let options = SelectSourcesOptions::default()
        .set_cursor_mode(mode)
        .set_sources(source)
        .set_multiple(false)
        .set_persist_mode(persist)
        .set_restore_token(token.as_deref());
    portal.select_sources(&session, options).await?.response()?;
    let streams = portal
        .start(&session, None, StartCastOptions::default())
        .await?
        .response()?;
    if let (Some(path), Some(token)) = (&path, streams.restore_token()) {
        // Without the stored token the next recording only asks again.
        let _ = save_token(path, token);
    }
    let stream = streams.streams().first().ok_or(ashpd::Error::NoResponse)?;
    let logical = stream.size().map(|(w, h)| {
        let (x, y) = stream.position().unwrap_or_default();
        (Point { x, y }, (w.max(0) as u32, h.max(0) as u32))
    });
    Ok(Picked {
        node: stream.pipe_wire_node_id(),
        logical,
        metadata: mode == CursorMode::METADATA,
        session,
        portal,
    })
}

async fn remote(picked: &Picked) -> ashpd::Result<OwnedFd> {
    let options = OpenPipeWireRemoteOptions::default();
    picked
        .portal
        .open_pipe_wire_remote(&picked.session, options)
        .await
}

async fn open(request: &RecordingRequest) -> ashpd::Result<Cast> {
    let picked = pick(request).await?;
    let video = remote(&picked).await?;
    let cursor = if picked.metadata {
        Some(remote(&picked).await?)
    } else {
        None
    };
    Ok(Cast {
        video,
        cursor,
        node: picked.node,
        logical: picked.logical,
        region: match request.target {
            Target::Region(region) => Some(region),
            _ => None,
        },
        window: request.target == Target::ActiveWindow,
        metadata: picked.metadata,
        session: picked.session,
    })
}

impl Cast {
    pub fn open(request: &RecordingRequest) -> Result<Self> {
        pollster::block_on(open(request)).map_err(portal_error)
    }

    pub fn pointer_metadata(&self) -> bool {
        self.metadata
    }

    /// Cropping needs the frames in system memory, so only regions and windows, whose size may be
    /// odd, pay for it.
    pub fn description(&self, fps: u32) -> String {
        let crop = if self.region.is_some() || self.window {
            // A window can be resized, but the size of a video is fixed.
            " ! videoconvert ! videocrop name=crop ! videoscale ! capsfilter name=size"
        } else {
            ""
        };
        // Unchanged screens send no frames; the keepalive repeats the last one so that ripples and
        // keys still animate.
        format!(
            "pipewiresrc name=source fd={} path={} do-timestamp=true keepalive-time={} \
             ! videorate drop-only=true max-rate={fps}{crop}",
            self.video.as_raw_fd(),
            self.node,
            1000 / fps.max(1)
        )
    }

    pub fn mapping(&self) -> Mapping {
        // A window's logical size says nothing about its position.
        let logical = self.logical.map(|(position, size)| match self.window {
            true => (Point::default(), size),
            false => (position, size),
        });
        Mapping {
            logical,
            region: self.region,
        }
    }

    pub fn spawn(&mut self, shared: &Arc<Shared>) -> Result<Vec<JoinHandle<()>>> {
        let reader = self.cursor.take();
        Ok(reader
            .map(|fd| pw_cursor::spawn(fd, self.node, shared))
            .into_iter()
            .collect())
    }
}

impl Drop for Cast {
    fn drop(&mut self) {
        // Ends the "screen is being shared" indicator.
        let _ = pollster::block_on(self.session.close());
    }
}
