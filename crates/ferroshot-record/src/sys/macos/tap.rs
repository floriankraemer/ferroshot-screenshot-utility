//! A listen-only event tap on its own run loop thread.

use super::{clock, keys, objc, presses};
use crate::{Modifiers, MouseButton, Result};
use objc2_core_foundation::{
    CFMachPort, CFRetained, CFRunLoop, CGPoint, kCFRunLoopCommonModes, kCFRunLoopDefaultMode,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType,
};
use std::cell::OnceCell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// An event in global points, stamped with the host clock.
pub struct Raw {
    pub stamp: Duration,
    pub kind: RawKind,
}

pub enum RawKind {
    Moved(CGPoint),
    Button(MouseButton, bool, CGPoint),
    /// Key code, label and modifiers of a press.
    KeyDown(u16, String, Modifiers),
    KeyUp(u16),
    /// The system switched the tap off for a moment, so releases may be missing.
    Lost,
}

struct Context {
    sender: Sender<Raw>,
    port: OnceCell<CFRetained<CFMachPort>>,
}

/// Stops the thread when dropped.
pub struct Tap {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

const MOUSE: [CGEventType; 10] = [
    CGEventType::MouseMoved,
    CGEventType::LeftMouseDown,
    CGEventType::LeftMouseUp,
    CGEventType::LeftMouseDragged,
    CGEventType::RightMouseDown,
    CGEventType::RightMouseUp,
    CGEventType::RightMouseDragged,
    CGEventType::OtherMouseDown,
    CGEventType::OtherMouseUp,
    CGEventType::OtherMouseDragged,
];

impl Tap {
    /// Keys are only asked for when `keys` is true, so without it they never reach this process.
    pub fn start(keys: bool, sender: Sender<Raw>) -> Result<Self> {
        let keyboard = [CGEventType::KeyDown, CGEventType::KeyUp];
        let mask = MOUSE
            .iter()
            .chain(keyboard.iter().filter(|_| keys))
            .fold(0_u64, |mask, kind| mask | 1 << kind.0);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let (ready, started) = mpsc::channel();
        let thread = thread::spawn(move || listen(mask, sender, &stopped, &ready));
        let tap = Self {
            stop,
            thread: Some(thread),
        };
        objc::wait(&started, "the input listener")??;
        Ok(tap)
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn listen(mask: u64, sender: Sender<Raw>, stop: &AtomicBool, ready: &Sender<Result<()>>) {
    let context = Box::new(Context {
        sender,
        port: OnceCell::new(),
    });
    let user_info = std::ptr::from_ref::<Context>(&context).cast_mut().cast();
    // SAFETY: `context` outlives the tap, which is invalidated before this function returns, and
    // the callback only runs on this thread's run loop.
    let port = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::ListenOnly,
            mask,
            Some(on_event),
            user_info,
        )
    };
    let source = port
        .as_deref()
        .and_then(|port| CFMachPort::new_run_loop_source(None, Some(port), 0));
    let (Some(port), Some(source), Some(run_loop)) = (port, source, CFRunLoop::current()) else {
        let _ = ready.send(Err(objc::backend("cannot listen to mouse and keyboard")));
        return;
    };
    // SAFETY: constants of CoreFoundation.
    let (common, default) = unsafe { (kCFRunLoopCommonModes, kCFRunLoopDefaultMode) };
    run_loop.add_source(Some(&source), common);
    let _ = context.port.set(port.clone());
    let _ = ready.send(Ok(()));
    while !stop.load(Ordering::Relaxed) {
        CFRunLoop::run_in_mode(default, 0.1, false);
    }
    CGEvent::tap_enable(&port, false);
    port.invalidate();
}

unsafe extern "C-unwind" fn on_event(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: `user_info` is the live `Context` of `listen`, and `event` is valid during the call.
    let (context, borrowed) = unsafe { (&*user_info.cast::<Context>(), event.as_ref()) };
    handle(context, kind, borrowed);
    event.as_ptr()
}

fn handle(context: &Context, kind: CGEventType, event: &CGEvent) {
    let disabled =
        kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput;
    if disabled {
        if let Some(port) = context.port.get() {
            CGEvent::tap_enable(port, true);
        }
        send(context, RawKind::Lost);
        return;
    }
    if let Some(kind) = translate(kind, event) {
        send(context, kind);
    }
}

fn send(context: &Context, kind: RawKind) {
    let _ = context.sender.send(Raw {
        stamp: clock::now(),
        kind,
    });
}

fn translate(kind: CGEventType, event: &CGEvent) -> Option<RawKind> {
    let at = CGEvent::location(Some(event));
    let button = |button, pressed| Some(RawKind::Button(button, pressed, at));
    match kind {
        CGEventType::LeftMouseDown => button(MouseButton::Left, true),
        CGEventType::LeftMouseUp => button(MouseButton::Left, false),
        CGEventType::RightMouseDown => button(MouseButton::Right, true),
        CGEventType::RightMouseUp => button(MouseButton::Right, false),
        CGEventType::OtherMouseDown => button(other_button(event), true),
        CGEventType::OtherMouseUp => button(other_button(event), false),
        CGEventType::KeyDown => key_down(event),
        CGEventType::KeyUp => Some(RawKind::KeyUp(key_code(event)?)),
        _ => Some(RawKind::Moved(at)),
    }
}

fn other_button(event: &CGEvent) -> MouseButton {
    let number = CGEvent::integer_value_field(Some(event), CGEventField::MouseEventButtonNumber);
    if number == 2 {
        MouseButton::Middle
    } else {
        MouseButton::Other
    }
}

fn key_code(event: &CGEvent) -> Option<u16> {
    let code = CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventKeycode);
    u16::try_from(code).ok()
}

fn key_down(event: &CGEvent) -> Option<RawKind> {
    let code = key_code(event)?;
    let label = keys::label(code, event)?;
    let flags = CGEvent::flags(Some(event));
    let held = |flag: CGEventFlags| flags.0 & flag.0 != 0;
    let modifiers = Modifiers {
        ctrl: held(CGEventFlags::MaskControl),
        alt: held(CGEventFlags::MaskAlternate),
        shift: held(CGEventFlags::MaskShift),
        meta: held(CGEventFlags::MaskCommand),
    };
    let modifiers = presses::shortcut_modifiers(modifiers, keys::types_text(code));
    Some(RawKind::KeyDown(code, label, modifiers))
}
