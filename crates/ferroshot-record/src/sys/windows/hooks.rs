//! Low-level mouse and keyboard hooks on a thread of their own. The callbacks only stamp the
//! event and queue it: Windows drops hooks that are slow.

use super::clock;
use super::fail::Context;
use crate::{Modifiers, MouseButton, RecordError, Result};
use std::cell::OnceCell;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT,
    PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

/// Room for seconds of mouse movement; further events are dropped.
const QUEUE: usize = 4096;

/// An event as the hook saw it, in virtual desktop pixels. Deliberately not `Debug`: it holds keys.
pub(super) struct RawEvent {
    pub stamp: Duration,
    pub kind: Raw,
}

pub(super) enum Raw {
    Move(i32, i32),
    Button {
        button: MouseButton,
        pressed: bool,
        at: (i32, i32),
    },
    Key {
        code: u16,
        scan: u32,
        pressed: bool,
        modifiers: Modifiers,
        alt_gr: bool,
    },
}

thread_local! {
    static SINK: OnceCell<SyncSender<RawEvent>> = const { OnceCell::new() };
}

pub(super) struct Hooks {
    pub events: Receiver<RawEvent>,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Hooks {
    /// The keyboard hook is only installed when `keyboard` is set.
    pub(super) fn install(keyboard: bool) -> Result<Self> {
        let (sink, events) = sync_channel(QUEUE);
        let (ready, started) = sync_channel(1);
        let thread = std::thread::spawn(move || run(sink, keyboard, &ready));
        let thread_id = started
            .recv()
            .map_err(|_| RecordError::Backend("the input hooks did not start".into()))??;
        Ok(Self {
            events,
            thread_id,
            thread: Some(thread),
        })
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        // SAFETY: the thread has a message queue since before it reported ready.
        let posted = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let (Ok(()), Some(thread)) = (posted, self.thread.take()) {
            let _ = thread.join();
        }
    }
}

fn run(sink: SyncSender<RawEvent>, keyboard: bool, ready: &SyncSender<Result<u32>>) {
    super::com::use_physical_pixels();
    SINK.with(|cell| {
        let _ = cell.set(sink);
    });
    let mut message = MSG::default();
    // SAFETY: creates the message queue of this thread.
    let _ = unsafe { PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE) };
    let hooks = match install(keyboard) {
        Ok(hooks) => hooks,
        Err(err) => {
            let _ = ready.send(Err(err));
            return;
        }
    };
    // SAFETY: a plain getter.
    let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
    // SAFETY: low-level hooks are called while this thread waits for messages.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {}
    for hook in hooks {
        // SAFETY: installed above, removed once.
        let _ = unsafe { UnhookWindowsHookEx(hook) };
    }
}

fn install(keyboard: bool) -> Result<Vec<HHOOK>> {
    // SAFETY: the callbacks have the signature of low-level hooks.
    let mouse = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0) }
        .during("watch the mouse")?;
    if !keyboard {
        return Ok(vec![mouse]);
    }
    // SAFETY: as above.
    let keys = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0) }
        .during("watch the keyboard")?;
    Ok(vec![mouse, keys])
}

fn send(kind: Raw) {
    let event = RawEvent {
        stamp: clock::now(),
        kind,
    };
    SINK.with(|cell| {
        if let Some(sink) = cell.get() {
            let _ = sink.try_send(event);
        }
    });
}

unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for this hook `data` points to a MSLLHOOKSTRUCT.
        let info = unsafe { &*(data.0 as *const MSLLHOOKSTRUCT) };
        if let Some(kind) = mouse_event(message.0 as u32, info.pt) {
            send(kind);
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(None, code, message, data) }
}

fn mouse_event(message: u32, at: POINT) -> Option<Raw> {
    let (button, pressed) = match message {
        WM_MOUSEMOVE => return Some(Raw::Move(at.x, at.y)),
        WM_LBUTTONDOWN => (MouseButton::Left, true),
        WM_LBUTTONUP => (MouseButton::Left, false),
        WM_RBUTTONDOWN => (MouseButton::Right, true),
        WM_RBUTTONUP => (MouseButton::Right, false),
        WM_MBUTTONDOWN => (MouseButton::Middle, true),
        WM_MBUTTONUP => (MouseButton::Middle, false),
        WM_XBUTTONDOWN => (MouseButton::Other, true),
        WM_XBUTTONUP => (MouseButton::Other, false),
        _ => return None,
    };
    Some(Raw::Button {
        button,
        pressed,
        at: (at.x, at.y),
    })
}

unsafe extern "system" fn on_key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for this hook `data` points to a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        let pressed = match message.0 as u32 {
            WM_KEYDOWN | WM_SYSKEYDOWN => Some(true),
            WM_KEYUP | WM_SYSKEYUP => Some(false),
            _ => None,
        };
        if let Some(pressed) = pressed {
            send(Raw::Key {
                code: info.vkCode as u16,
                scan: info.scanCode,
                pressed,
                modifiers: held_modifiers(),
                // AltGr arrives as left control plus right alt.
                alt_gr: held(VK_RMENU) && held(VK_LCONTROL),
            });
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(None, code, message, data) }
}

fn held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: any key code is accepted.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

fn held_modifiers() -> Modifiers {
    Modifiers {
        ctrl: held(VK_CONTROL),
        alt: held(VK_MENU),
        shift: held(VK_SHIFT),
        meta: held(VK_LWIN) || held(VK_RWIN),
    }
}

/// Whether the key is physically down right now.
pub(super) fn is_down(code: u16) -> bool {
    held(VIRTUAL_KEY(code))
}
