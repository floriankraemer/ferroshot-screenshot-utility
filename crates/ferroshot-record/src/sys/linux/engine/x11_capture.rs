//! X11: a fixed-rate XShm grab of the root window into an `appsrc`, and the XFixes pointer.

use super::shared::{self, Shared};
use super::{area, plugins, pointer};
use crate::{InputKind, Point, PointerImage, RecordError, Rect, Result, Target};
use ferroshot_core::capture::default_backend;
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::AppSrc;
use memmap2::Mmap;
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

pub struct Grab {
    /// Root window coordinates, even sides.
    area: Rect,
    scale: f32,
}

/// The monitor scale and the area of `target`.
fn resolve(target: Target) -> Result<(Rect, f32)> {
    let monitors = default_backend()
        .monitors()
        .map_err(|err| RecordError::Backend(format!("cannot list the monitors: {err:?}")))?;
    let primary_scale = monitors.first().map_or(1.0, |m| m.scale);
    match target {
        Target::Monitor(id) => monitors
            .iter()
            .find(|m| m.id == id)
            .map(|m| (m.rect, m.scale))
            .ok_or_else(|| RecordError::DeviceLost(format!("monitor {id}"))),
        Target::Region(region) => Ok((region, primary_scale)),
        Target::ActiveWindow => Err(RecordError::Unsupported(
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

/// The shared memory segment the server writes the frames into.
struct Segment {
    id: u32,
    memory: Mmap,
}

struct Screen {
    conn: RustConnection,
    root: u32,
    area: Rect,
    /// `None` for a remote server, which falls back to plain image requests.
    shm: Option<Segment>,
    cursor_serial: Option<u32>,
    pointer: Option<Point>,
}

fn segment(conn: &RustConnection, len: u32) -> Option<Segment> {
    let id = conn.generate_id().ok()?;
    let reply = conn.shm_create_segment(id, len, false).ok()?.reply().ok()?;
    let file = File::from(reply.shm_fd);
    // SAFETY: the segment is written only by the server, and read only after it replied to the
    // request that fills it.
    let memory = unsafe { Mmap::map(&file) }.ok()?;
    Some(Segment { id, memory })
}

impl Screen {
    fn connect(area: Rect) -> Result<Self> {
        let (conn, screen) = RustConnection::connect(None).map_err(plugins::backend)?;
        let root = conn.setup().roots[screen].root;
        conn.xfixes_query_version(5, 0)
            .map_err(plugins::backend)?
            .reply()
            .map_err(plugins::backend)?;
        let len = area.w * area.h * 4;
        let shm = segment(&conn, len);
        Ok(Self {
            conn,
            root,
            area,
            shm,
            cursor_serial: None,
            pointer: None,
        })
    }

    fn grab(&self) -> Result<gst::Buffer> {
        let too_large = || RecordError::Unsupported("a screen larger than 32767 pixels".into());
        let x = i16::try_from(self.area.x).map_err(|_| too_large())?;
        let y = i16::try_from(self.area.y).map_err(|_| too_large())?;
        let w = u16::try_from(self.area.w).map_err(|_| too_large())?;
        let h = u16::try_from(self.area.h).map_err(|_| too_large())?;
        let Some(shm) = &self.shm else {
            let reply = self
                .conn
                .get_image(ImageFormat::Z_PIXMAP, self.root, x, y, w, h, !0)
                .map_err(plugins::backend)?
                .reply()
                .map_err(plugins::backend)?;
            return Ok(gst::Buffer::from_mut_slice(reply.data));
        };
        let format = ImageFormat::Z_PIXMAP.into();
        self.conn
            .shm_get_image(self.root, x, y, w, h, !0, format, shm.id, 0)
            .map_err(plugins::backend)?
            .reply()
            .map_err(plugins::backend)?;
        let len = self.area.w as usize * self.area.h as usize * 4;
        Ok(gst::Buffer::from_mut_slice(shm.memory[..len].to_vec()))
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

fn run(mut screen: Screen, source: &AppSrc, shared: &Shared) -> Result<()> {
    let period = Duration::from_secs(1) / shared.settings().fps.max(1);
    let limit = u64::from(screen.area.w * screen.area.h * 4) * QUEUED_FRAMES;
    let mut next = shared::now();
    while !shared.stopping() {
        screen.pointer(shared)?;
        if source.current_level_bytes() >= limit {
            shared.add_dropped();
        } else {
            let mut buffer = screen.grab()?;
            if let Some(buffer) = buffer.get_mut() {
                // The stage replaces this with the position in the video.
                buffer.set_pts(gst::ClockTime::from_nseconds(
                    shared::now().as_nanos() as u64
                ));
            }
            // Fails only while the pipeline shuts down.
            let _ = source.push_buffer(buffer);
        }
        next = (next + period).max(shared::now());
        thread::sleep(next.saturating_sub(shared::now()));
    }
    Ok(())
}
