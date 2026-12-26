//! The Wayland pointer. `pipewiresrc` drops the cursor metadata of a ScreenCast stream, so a second
//! consumer of the same node reads it, without ever mapping a frame.

use super::shared::Shared;
use super::{plugins, pointer};
use crate::{InputKind, Point, PointerImage, RecorderEvent, Result};
use libspa_sys as spa;
use pipewire_sys as pw;
use std::ffi::c_void;
use std::os::fd::{IntoRawFd, OwnedFd};
use std::ptr::{self, NonNull};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Largest cursor bitmap asked for, per side.
const MAX_CURSOR: u32 = 384;
const POLL: Duration = Duration::from_millis(50);

/// Serialises SPA pods: size, type and body, padded to eight bytes.
#[derive(Default)]
struct Pod {
    words: Vec<u32>,
}

impl Pod {
    fn value(&mut self, kind: u32, body: &[u32]) {
        self.words.extend([body.len() as u32 * 4, kind]);
        self.words.extend_from_slice(body);
        if !body.len().is_multiple_of(2) {
            self.words.push(0);
        }
    }

    /// A property holding one value.
    fn prop(&mut self, key: u32, kind: u32, body: &[u32]) {
        self.words.extend([key, 0]);
        self.value(kind, body);
    }

    /// A property offering a choice between values of `width` words; `values` are the default
    /// followed by the alternatives or the bounds.
    fn choice(&mut self, key: u32, choice: u32, kind: u32, width: usize, values: &[u32]) {
        let mut body = vec![choice, 0, width as u32 * 4, kind];
        body.extend_from_slice(values);
        self.prop(key, spa::SPA_TYPE_Choice, &body);
    }

    /// The finished object, in the eight byte aligned form PipeWire reads.
    fn object(kind: u32, id: u32, props: impl FnOnce(&mut Self)) -> Vec<u64> {
        let mut body = Self::default();
        props(&mut body);
        let mut words = vec![kind, id];
        words.extend(body.words);
        let mut pod = Self::default();
        pod.value(spa::SPA_TYPE_Object, &words);
        // Little-endian word order, which every supported Linux target uses.
        pod.words
            .chunks(2)
            .map(|pair| u64::from(pair[0]) | (u64::from(pair[1]) << 32))
            .collect()
    }
}

fn format_param() -> Vec<u64> {
    let formats = [
        spa::SPA_VIDEO_FORMAT_BGRx,
        spa::SPA_VIDEO_FORMAT_BGRx,
        spa::SPA_VIDEO_FORMAT_BGRA,
        spa::SPA_VIDEO_FORMAT_RGBx,
        spa::SPA_VIDEO_FORMAT_RGBA,
    ];
    Pod::object(
        spa::SPA_TYPE_OBJECT_Format,
        spa::SPA_PARAM_EnumFormat,
        |p| {
            let id = spa::SPA_TYPE_Id;
            p.prop(spa::SPA_FORMAT_mediaType, id, &[spa::SPA_MEDIA_TYPE_video]);
            p.prop(
                spa::SPA_FORMAT_mediaSubtype,
                id,
                &[spa::SPA_MEDIA_SUBTYPE_raw],
            );
            p.choice(
                spa::SPA_FORMAT_VIDEO_format,
                spa::SPA_CHOICE_Enum,
                id,
                1,
                &formats,
            );
            p.choice(
                spa::SPA_FORMAT_VIDEO_size,
                spa::SPA_CHOICE_Range,
                spa::SPA_TYPE_Rectangle,
                2,
                &[1920, 1080, 1, 1, 16384, 16384],
            );
            p.choice(
                spa::SPA_FORMAT_VIDEO_framerate,
                spa::SPA_CHOICE_Range,
                spa::SPA_TYPE_Fraction,
                2,
                &[60, 1, 0, 1, 1000, 1],
            );
        },
    )
}

fn meta_size(side: u32) -> u32 {
    (size_of::<spa::spa_meta_cursor>() + size_of::<spa::spa_meta_bitmap>()) as u32 + side * side * 4
}

fn meta_param() -> Vec<u64> {
    Pod::object(spa::SPA_TYPE_OBJECT_ParamMeta, spa::SPA_PARAM_Meta, |p| {
        p.prop(
            spa::SPA_PARAM_META_type,
            spa::SPA_TYPE_Id,
            &[spa::SPA_META_Cursor],
        );
        let sizes = [meta_size(64), meta_size(1), meta_size(MAX_CURSOR)];
        p.choice(
            spa::SPA_PARAM_META_size,
            spa::SPA_CHOICE_Range,
            spa::SPA_TYPE_Int,
            1,
            &sizes,
        );
    })
}

struct Listener {
    stream: *mut pw::pw_stream,
    shared: Arc<Shared>,
    at: Option<Point>,
    /// The last bitmap; it is only sent when it changes.
    image: Option<Arc<PointerImage>>,
    shown: Option<Arc<PointerImage>>,
}

/// The cursor bitmap inside a cursor meta, if it carries one; an empty one hides the pointer. Every
/// offset is checked against the size of the meta.
///
/// # Safety
/// `meta` must be a cursor meta of a buffer that is currently dequeued.
unsafe fn bitmap(meta: &spa::spa_meta) -> Option<Option<Arc<PointerImage>>> {
    // SAFETY: the caller guarantees `meta.size` readable bytes at `meta.data`.
    let bytes = unsafe { std::slice::from_raw_parts(meta.data.cast::<u8>(), meta.size as usize) };
    // SAFETY: the caller of `read` checked that the meta holds a cursor header.
    let cursor = unsafe { meta.data.cast::<spa::spa_meta_cursor>().read_unaligned() };
    let offset = cursor.bitmap_offset as usize;
    let end = offset.checked_add(size_of::<spa::spa_meta_bitmap>())?;
    if offset == 0 || end > bytes.len() {
        return None;
    }
    // SAFETY: the bitmap header lies inside `bytes`, as just checked.
    let map = unsafe {
        bytes[offset..]
            .as_ptr()
            .cast::<spa::spa_meta_bitmap>()
            .read_unaligned()
    };
    let (width, height) = (map.size.width, map.size.height);
    if width == 0 || height == 0 {
        return Some(None);
    }
    let stride = usize::try_from(map.stride).ok()?;
    let row = width as usize * 4;
    let sized = width <= MAX_CURSOR && height <= MAX_CURSOR;
    if !sized || stride < row {
        return None;
    }
    let start = offset.checked_add(map.offset as usize)?;
    let data = bytes.get(start..start.checked_add(stride.checked_mul(height as usize)?)?)?;
    let bgra = matches!(
        map.format,
        spa::SPA_VIDEO_FORMAT_BGRA | spa::SPA_VIDEO_FORMAT_BGRx
    );
    let words = data.chunks(stride).flat_map(move |line| {
        line[..row]
            .as_chunks::<4>()
            .0
            .iter()
            .map(move |&[x, y, z, a]| {
                let (r, b) = if bgra { (z, x) } else { (x, z) };
                u32::from_be_bytes([a, r, y, b])
            })
    });
    let hotspot = Point {
        x: cursor.hotspot.x,
        y: cursor.hotspot.y,
    };
    Some(Some(pointer::from_premultiplied(
        width, height, hotspot, words,
    )))
}

impl Listener {
    fn show(&mut self, image: Option<Arc<PointerImage>>) {
        if self.shown.as_ref().map(Arc::as_ptr) == image.as_ref().map(Arc::as_ptr) {
            return;
        }
        self.shown.clone_from(&image);
        self.shared.pointer_image(image);
    }

    /// # Safety
    /// `buffer` must be a dequeued buffer of the stream.
    unsafe fn read(&mut self, buffer: *const spa::spa_buffer) {
        // SAFETY: PipeWire hands out `n_metas` valid metas with each buffer.
        let metas =
            unsafe { std::slice::from_raw_parts((*buffer).metas, (*buffer).n_metas as usize) };
        let cursor = metas.iter().find(|meta| {
            meta.type_ == spa::SPA_META_Cursor
                && meta.size as usize >= size_of::<spa::spa_meta_cursor>()
        });
        let Some(meta) = cursor else {
            return;
        };
        // SAFETY: the size was checked just above.
        let header = unsafe { meta.data.cast::<spa::spa_meta_cursor>().read_unaligned() };
        if header.id == 0 {
            return self.show(None);
        }
        // SAFETY: the meta belongs to the dequeued buffer.
        if let Some(image) = unsafe { bitmap(meta) } {
            self.image = image;
        }
        self.show(self.image.clone());
        let at = Point {
            x: header.position.x,
            y: header.position.y,
        };
        if self.at != Some(at) {
            self.at = Some(at);
            self.shared.input(InputKind::PointerMoved(at));
        }
    }
}

/// # Safety
/// Called by PipeWire with the `Listener` registered for the stream.
unsafe extern "C" fn process(data: *mut c_void) {
    // SAFETY: `data` is the listener, used only from the loop thread.
    unsafe {
        let listener = &mut *data.cast::<Listener>();
        let buffer = pw::pw_stream_dequeue_buffer(listener.stream);
        if buffer.is_null() {
            return;
        }
        listener.read((*buffer).buffer.cast());
        pw::pw_stream_queue_buffer(listener.stream, buffer);
    }
}

/// # Safety
/// Called by PipeWire with the `Listener` registered for the stream.
unsafe extern "C" fn param_changed(data: *mut c_void, id: u32, param: *const spa::spa_pod) {
    if id != spa::SPA_PARAM_Format || param.is_null() {
        return;
    }
    let meta = meta_param();
    let mut params = [meta.as_ptr().cast::<spa::spa_pod>()];
    // SAFETY: `data` is the listener; the pod outlives the call, which copies it.
    unsafe {
        let listener = &*data.cast::<Listener>();
        pw::pw_stream_update_params(listener.stream, params.as_mut_ptr(), 1);
    }
}

fn non_null<T>(pointer: *mut T) -> Result<NonNull<T>> {
    NonNull::new(pointer).ok_or_else(|| plugins::backend("cannot connect to PipeWire"))
}

/// The PipeWire objects; `Drop` tears them down.
struct Connection {
    thread: NonNull<pw::pw_thread_loop>,
    context: *mut pw::pw_context,
    listener: Box<Listener>,
    hook: Box<spa::spa_hook>,
    events: Box<pw::pw_stream_events>,
}

impl Connection {
    fn open(fd: OwnedFd, node: u32, shared: Arc<Shared>) -> Result<Self> {
        // SAFETY: plain construction calls; the result is checked, and the zeroed C structs are
        // valid with every callback unset.
        let mut connection = unsafe {
            pw::pw_init(ptr::null_mut(), ptr::null_mut());
            let name = c"ferroshot-cursor".as_ptr();
            Self {
                thread: non_null(pw::pw_thread_loop_new(name, ptr::null()))?,
                context: ptr::null_mut(),
                listener: Box::new(Listener {
                    stream: ptr::null_mut(),
                    shared,
                    at: None,
                    image: None,
                    shown: None,
                }),
                hook: Box::new(std::mem::zeroed()),
                events: Box::new(std::mem::zeroed()),
            }
        };
        // SAFETY: called once, before the loop thread starts.
        unsafe { connection.connect(fd, node)? };
        Ok(connection)
    }

    /// # Safety
    /// Must be called once, before the loop thread starts.
    unsafe fn connect(&mut self, fd: OwnedFd, node: u32) -> Result<()> {
        // SAFETY: the loop is not running yet, so no lock is needed; the listener, hook and events
        // are boxed and live as long as the stream.
        unsafe {
            let inner = pw::pw_thread_loop_get_loop(self.thread.as_ptr());
            self.context = non_null(pw::pw_context_new(inner, ptr::null_mut(), 0))?.as_ptr();
            // PipeWire owns the descriptor from here on.
            let core =
                pw::pw_context_connect_fd(self.context, fd.into_raw_fd(), ptr::null_mut(), 0);
            let core = non_null(core)?.as_ptr();
            let name = c"ferroshot-cursor".as_ptr();
            let stream = non_null(pw::pw_stream_new(core, name, ptr::null_mut()))?.as_ptr();
            self.listener.stream = stream;
            self.events.version = pw::PW_VERSION_STREAM_EVENTS;
            self.events.process = Some(process);
            self.events.param_changed = Some(param_changed);
            pw::pw_stream_add_listener(
                stream,
                ptr::from_mut(self.hook.as_mut()).cast(),
                self.events.as_ref(),
                ptr::from_mut(self.listener.as_mut()).cast(),
            );
            let format = format_param();
            let mut params = [format.as_ptr().cast::<spa::spa_pod>()];
            let connected = pw::pw_stream_connect(
                stream,
                spa::SPA_DIRECTION_INPUT,
                node,
                pw::pw_stream_flags_PW_STREAM_FLAG_AUTOCONNECT,
                params.as_mut_ptr(),
                1,
            );
            if connected < 0 || pw::pw_thread_loop_start(self.thread.as_ptr()) < 0 {
                return Err(plugins::backend("cannot read the pointer from PipeWire"));
            }
        }
        Ok(())
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: the loop is stopped first, so no callback runs while the rest is freed. Destroying
        // the context also destroys the core and the stream.
        unsafe {
            pw::pw_thread_loop_stop(self.thread.as_ptr());
            if !self.context.is_null() {
                pw::pw_context_destroy(self.context);
            }
            pw::pw_thread_loop_destroy(self.thread.as_ptr());
        }
    }
}

fn run(fd: OwnedFd, node: u32, shared: &Arc<Shared>) -> Result<()> {
    let _connection = Connection::open(fd, node, shared.clone())?;
    while !shared.stopping() {
        thread::sleep(POLL);
    }
    Ok(())
}

pub fn spawn(fd: OwnedFd, node: u32, shared: &Arc<Shared>) -> JoinHandle<()> {
    let shared = shared.clone();
    thread::spawn(move || {
        if run(fd, node, &shared).is_err() {
            // The video itself is unaffected, so this is not fatal.
            shared.send(RecorderEvent::PointerLost);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pods_are_padded_to_eight_bytes() {
        let pod = Pod::object(1, 2, |p| p.prop(3, 4, &[5]));
        // Header, object type and id, then key, flags, value header, value and padding.
        assert_eq!(pod.len(), 5);
        assert_eq!(pod[0] & 0xffff_ffff, 32);
    }
}
