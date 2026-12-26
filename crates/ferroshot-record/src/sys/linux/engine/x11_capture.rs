//! X11: a fixed-rate XShm grab of the root window into an `appsrc`, and the XFixes pointer.

use super::shared::{self, Shared};
use super::{area, plugins, pointer};
use crate::{InputKind, Point, PointerImage, RecordError, Rect, Result, Target};
use ferroshot_core::capture::{default_backend, region};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::AppSrc;
use memmap2::{Mmap, MmapOptions};
use std::fs::File;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::shm::ConnectionExt as _;
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};
use x11rb::rust_connection::RustConnection;

/// Frames waiting in the `appsrc` before new ones are dropped.
const QUEUED_FRAMES: u64 = 2;
/// More than the pipeline can hold. Each is as large as a frame.
const MAX_SEGMENTS: usize = 10;
/// An unchanged screen is still written this often.
const HEARTBEAT: Duration = Duration::from_millis(500);

pub struct Grab {
    /// Root window coordinates, even sides.
    area: Rect,
    scale: f32,
}

/// The monitor scale and the area of `target`.
fn resolve(target: Target) -> Result<(Rect, f32)> {
    let desktop = default_backend();
    let unlisted = |err| RecordError::Backend(format!("cannot list the monitors: {err:?}"));
    let monitors = desktop.monitors().map_err(unlisted)?;
    let primary_scale = monitors.first().map_or(1.0, |m| m.scale);
    match target {
        Target::Monitor(id) => monitors
            .iter()
            .find(|m| m.id == id)
            .map(|m| (m.rect, m.scale))
            .ok_or_else(|| RecordError::DeviceLost(format!("monitor {id}"))),
        Target::Region(region) => Ok((region, primary_scale)),
        Target::CurrentMonitor => region::current_monitor(&monitors, desktop.pointer())
            .map(|m| (m.rect, m.scale))
            .map_err(unlisted),
        Target::ActiveWindow | Target::WindowUnderCursor => Err(RecordError::Unsupported(
            "recording a single window on X11".into(),
        )),
    }
}

impl Grab {
    pub fn open(target: Target) -> Result<Self> {
        let (area, scale) = resolve(target)?;
        let (conn, screen) = RustConnection::connect(None).map_err(plugins::backend)?;
        let root = &conn.setup().roots[screen];
        if !matches!(root.root_depth, 24 | 32) {
            return Err(RecordError::Unsupported(format!(
                "a screen with {} bit colour",
                root.root_depth
            )));
        }
        let size = (
            u32::from(root.width_in_pixels),
            u32::from(root.height_in_pixels),
        );
        let (crop, _) = area::crop(size, None, Some(area))?;
        let area = Rect::new(
            crop.left as i32,
            crop.top as i32,
            size.0 - crop.left - crop.right,
            size.1 - crop.top - crop.bottom,
        );
        Ok(Self { area, scale })
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn origin(&self) -> Point {
        Point {
            x: self.area.x,
            y: self.area.y,
        }
    }

    pub fn description(&self, fps: u32) -> String {
        format!(
            "appsrc name=source is-live=true format=time \
             caps=video/x-raw,format=BGRx,width={},height={},framerate={fps}/1",
            self.area.w, self.area.h
        )
    }

    pub fn spawn(
        &self,
        pipeline: &gst::Pipeline,
        shared: &Arc<Shared>,
    ) -> Result<Vec<JoinHandle<()>>> {
        let source = plugins::element(pipeline, "source")?
            .downcast::<AppSrc>()
            .map_err(|_| plugins::backend("the source is not an appsrc"))?;
        let screen = Screen::connect(self.area)?;
        let shared = shared.clone();
        let worker = thread::spawn(move || {
            if let Err(error) = run(screen, &source, &shared) {
                shared.fail(error);
            }
        });
        Ok(vec![worker])
    }
}

/// Shared memory that the server writes a frame into.
struct Segment {
    id: u32,
    memory: Mmap,
}

/// A frame in the pipeline. Its segment is free again once every holder has let go of it.
struct Picture(Arc<Segment>);

impl AsRef<[u8]> for Picture {
    fn as_ref(&self) -> &[u8] {
        &self.0.memory
    }
}

/// The grabbed area as the protocol wants it.
#[derive(Clone, Copy)]
struct Area {
    x: i16,
    y: i16,
    w: u16,
    h: u16,
}

impl Area {
    fn new(rect: Rect) -> Option<Self> {
        Some(Self {
            x: rect.x.try_into().ok()?,
            y: rect.y.try_into().ok()?,
            w: rect.w.try_into().ok()?,
            h: rect.h.try_into().ok()?,
        })
    }

    fn bytes(self) -> usize {
        usize::from(self.w) * usize::from(self.h) * 4
    }
}

struct Screen {
    conn: RustConnection,
    root: u32,
    area: Area,
    /// Created as needed. Empty for a remote server, which gets plain image requests.
    segments: Vec<Arc<Segment>>,
    /// The frame pushed last, and when.
    pushed: Option<(gst::Buffer, Duration)>,
    cursor_serial: Option<u32>,
    pointer: Option<Point>,
}

fn segment(conn: &RustConnection, len: usize) -> Option<Arc<Segment>> {
    let id = conn.generate_id().ok()?;
    let size = u32::try_from(len).ok()?;
    let reply = conn
        .shm_create_segment(id, size, false)
        .ok()?
        .reply()
        .ok()?;
    let file = File::from(reply.shm_fd);
    // SAFETY: only the server writes the segment, and only into one that no frame holds.
    let memory = unsafe { MmapOptions::new().len(len).map(&file) }.ok()?;
    Some(Arc::new(Segment { id, memory }))
}

fn same_picture(a: &gst::Buffer, b: &gst::Buffer) -> bool {
    match (a.map_readable(), b.map_readable()) {
        (Ok(a), Ok(b)) => a.as_slice() == b.as_slice(),
        _ => false,
    }
}

impl Screen {
    fn connect(area: Rect) -> Result<Self> {
        let area = Area::new(area)
            .ok_or_else(|| RecordError::Unsupported("a screen larger than 32767 pixels".into()))?;
        let (conn, screen) = RustConnection::connect(None).map_err(plugins::backend)?;
        let root = conn.setup().roots[screen].root;
        conn.xfixes_query_version(5, 0)
            .map_err(plugins::backend)?
            .reply()
            .map_err(plugins::backend)?;
        let segments = segment(&conn, area.bytes()).into_iter().collect();
        Ok(Self {
            conn,
            root,
            area,
            segments,
            pushed: None,
            cursor_serial: None,
            pointer: None,
        })
    }

    fn free_segment(&mut self) -> Option<Arc<Segment>> {
        // `get_mut` also makes sure that the last reader is really done.
        let free = |s: &mut Arc<Segment>| Arc::get_mut(s).is_some();
        if let Some(index) = self.segments.iter_mut().position(free) {
            return Some(self.segments[index].clone());
        }
        if self.segments.len() >= MAX_SEGMENTS {
            return None;
        }
        let segment = segment(&self.conn, self.area.bytes())?;
        self.segments.push(segment.clone());
        Some(segment)
    }

    /// `None` while the pipeline holds every segment.
    fn grab(&mut self) -> Result<Option<gst::Buffer>> {
        let Area { x, y, w, h } = self.area;
        if self.segments.is_empty() {
            let reply = self
                .conn
                .get_image(ImageFormat::Z_PIXMAP, self.root, x, y, w, h, !0)
                .map_err(plugins::backend)?
                .reply()
                .map_err(plugins::backend)?;
            return Ok(Some(gst::Buffer::from_slice(reply.data)));
        }
        let Some(segment) = self.free_segment() else {
            return Ok(None);
        };
        let format = ImageFormat::Z_PIXMAP.into();
        self.conn
            .shm_get_image(self.root, x, y, w, h, !0, format, segment.id, 0)
            .map_err(plugins::backend)?
            .reply()
            .map_err(plugins::backend)?;
        Ok(Some(gst::Buffer::from_slice(Picture(segment))))
    }

    /// Pushes the current picture unless nothing changed since the last one.
    fn frame(&mut self, source: &AppSrc, shared: &Shared) -> Result<()> {
        if source.current_level_bytes() >= self.area.bytes() as u64 * QUEUED_FRAMES {
            shared.add_dropped();
            return Ok(());
        }
        let Some(picture) = self.grab()? else {
            shared.add_dropped();
            return Ok(());
        };
        let recent = self.pushed.as_ref().is_some_and(|(last, at)| {
            shared::now() < *at + HEARTBEAT && same_picture(last, &picture)
        });
        if recent && shared.still() {
            return Ok(());
        }
        push(source, &picture);
        self.pushed = Some((picture, shared::now()));
        Ok(())
    }

    /// Reports the pointer position and shape when they changed.
    fn pointer(&mut self, shared: &Shared) -> Result<()> {
        let cursor = self
            .conn
            .xfixes_get_cursor_image()
            .map_err(plugins::backend)?
            .reply()
            .map_err(plugins::backend)?;
        if self.cursor_serial != Some(cursor.cursor_serial) {
            self.cursor_serial = Some(cursor.cursor_serial);
            shared.pointer_image(Some(image(&cursor)));
        }
        let at = Point {
            x: i32::from(cursor.x),
            y: i32::from(cursor.y),
        };
        if self.pointer != Some(at) {
            self.pointer = Some(at);
            shared.input(InputKind::PointerMoved(at));
        }
        Ok(())
    }
}

fn image(cursor: &x11rb::protocol::xfixes::GetCursorImageReply) -> Arc<PointerImage> {
    let hotspot = Point {
        x: i32::from(cursor.xhot),
        y: i32::from(cursor.yhot),
    };
    pointer::from_premultiplied(
        u32::from(cursor.width),
        u32::from(cursor.height),
        hotspot,
        cursor.cursor_image.iter().copied(),
    )
}

/// The copy shares the pixels.
fn push(source: &AppSrc, picture: &gst::Buffer) {
    let mut buffer = picture.copy();
    if let Some(buffer) = buffer.get_mut() {
        // The stage turns this into the position in the video.
        buffer.set_pts(gst::ClockTime::from_nseconds(
            shared::now().as_nanos() as u64
        ));
    }
    // Fails only while the pipeline shuts down.
    let _ = source.push_buffer(buffer);
}

fn run(mut screen: Screen, source: &AppSrc, shared: &Shared) -> Result<()> {
    let period = Duration::from_secs(1) / shared.settings().fps.max(1);
    let mut next = shared::now();
    while !shared.stopping() {
        screen.pointer(shared)?;
        if !shared.paused() {
            screen.frame(source, shared)?;
        }
        next = (next + period).max(shared::now());
        thread::sleep(next.saturating_sub(shared::now()));
    }
    // An unchanged screen was not written since; the video has to reach the end.
    if let Some((picture, _)) = &screen.pushed {
        push(source, picture);
    }
    Ok(())
}
