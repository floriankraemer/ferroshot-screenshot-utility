//! X11 clicks and keys through XInput2 raw events.

use super::keys::Keyboard;
use super::plugins;
use super::shared::Shared;
use crate::{InputKind, MouseButton, Point, Result};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{self, ConnectionExt as _, XIEventMask};
use x11rb::protocol::xproto::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

const POLL: Duration = Duration::from_millis(5);
/// The XInput constant that selects every master device.
const ALL_MASTER_DEVICES: u16 = 1;

fn connect() -> Result<(RustConnection, u32)> {
    let (conn, screen) = RustConnection::connect(None).map_err(plugins::backend)?;
    let root = conn.setup().roots[screen].root;
    conn.xinput_xi_query_version(2, 2)
        .map_err(plugins::backend)?
        .reply()
        .map_err(plugins::backend)?;
    Ok((conn, root))
}

pub fn available() -> bool {
    connect().is_ok()
}

fn keyboard(conn: &RustConnection) -> Result<Option<Keyboard>> {
    let setup = conn.setup();
    let (min, max) = (setup.min_keycode, setup.max_keycode);
    let mapping = conn
        .get_keyboard_mapping(min, max - min + 1)
        .map_err(plugins::backend)?
        .reply()
        .map_err(plugins::backend)?;
    // ponytail: the first layout group only; follow XKB group changes if a user needs it.
    let per_key = usize::from(mapping.keysyms_per_keycode).max(1);
    let keysyms = mapping.keysyms.chunks(per_key).map(|syms| syms[0]);
    Ok(Keyboard::new((u32::from(min)..).zip(keysyms)))
}

fn button(number: u32) -> Option<MouseButton> {
    match number {
        1 => Some(MouseButton::Left),
        2 => Some(MouseButton::Middle),
        3 => Some(MouseButton::Right),
        // 4 to 7 are the scroll wheel.
        4..=7 => None,
        _ => Some(MouseButton::Other),
    }
}

struct Listener {
    conn: RustConnection,
    root: u32,
    keyboard: Option<Keyboard>,
}

impl Listener {
    fn open(keys: bool) -> Result<Self> {
        let (conn, root) = connect()?;
        let mut mask = XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_BUTTON_RELEASE;
        let keyboard = if keys { keyboard(&conn)? } else { None };
        // Key events are only selected when keys are shown.
        if keyboard.is_some() {
            mask |= XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE;
        }
        let events = xinput::EventMask {
            deviceid: ALL_MASTER_DEVICES,
            mask: vec![mask],
        };
        conn.xinput_xi_select_events(root, &[events])
            .map_err(plugins::backend)?
            .check()
            .map_err(plugins::backend)?;
        Ok(Self {
            conn,
            root,
            keyboard,
        })
    }

    fn click(&self, number: u32, pressed: bool) -> Option<InputKind> {
        let button = button(number)?;
        let pointer = self.conn.query_pointer(self.root).ok()?.reply().ok()?;
        Some(InputKind::Button {
            button,
            pressed,
            at: Point {
                x: i32::from(pointer.root_x),
                y: i32::from(pointer.root_y),
            },
        })
    }

    fn convert(&mut self, event: Event) -> Option<InputKind> {
        match event {
            Event::XinputRawButtonPress(e) => self.click(e.detail, true),
            Event::XinputRawButtonRelease(e) => self.click(e.detail, false),
            Event::XinputRawKeyPress(e) => self.keyboard.as_mut()?.key(e.detail, true),
            Event::XinputRawKeyRelease(e) => self.keyboard.as_mut()?.key(e.detail, false),
            _ => None,
        }
    }

    // ponytail: polls every few milliseconds, so that stopping needs no wake-up pipe.
    fn run(mut self, shared: &Shared) -> Result<()> {
        while !shared.stopping() {
            let Some(event) = self.conn.poll_for_event().map_err(plugins::backend)? else {
                thread::sleep(POLL);
                continue;
            };
            if let Some(kind) = self.convert(event) {
                shared.input(kind);
            }
        }
        Ok(())
    }
}

pub fn spawn(shared: &Arc<Shared>) -> Result<JoinHandle<()>> {
    let listener = Listener::open(shared.settings().keys.show)?;
    let shared = shared.clone();
    Ok(thread::spawn(move || {
        if let Err(error) = listener.run(&shared) {
            shared.fail(error);
        }
    }))
}
