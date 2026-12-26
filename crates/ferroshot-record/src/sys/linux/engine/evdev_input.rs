//! Wayland clicks and keys, read from `/dev/input` after the user opted in. The devices are opened
//! read-only, and keyboards only while the key display is on.

use super::keys::{EVDEV_OFFSET, Keyboard};
use super::shared::Shared;
use crate::{InputAccess, InputKind, MouseButton, Point};
use evdev::{Device, EventSummary, KeyCode};
use std::ffi::{CString, c_char};
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use xkbcommon_dl::{
    XkbCommon, xkb_context_flags, xkb_keymap, xkb_keymap_compile_flags, xkb_rule_names,
    xkbcommon_option,
};

const POLL: Duration = Duration::from_millis(5);

fn event_nodes() -> Vec<PathBuf> {
    let Ok(dir) = fs::read_dir("/dev/input") else {
        return Vec::new();
    };
    dir.filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("event"))
        })
        .collect()
}

pub fn readable() -> bool {
    event_nodes()
        .iter()
        .any(|path| OpenOptions::new().read(true).open(path).is_ok())
}

fn wanted(device: &Device, keys: bool) -> bool {
    device.supported_keys().is_some_and(|supported| {
        supported.contains(KeyCode::BTN_LEFT) || (keys && supported.contains(KeyCode::KEY_A))
    })
}

// ponytail: devices plugged in during a recording are not picked up.
fn open_devices(keys: bool) -> Vec<Device> {
    event_nodes()
        .into_iter()
        .filter_map(|path| OpenOptions::new().read(true).open(path).ok())
        .filter_map(|file| Device::from_fd(file.into()).ok())
        .filter(|device| wanted(device, keys) && device.set_nonblocking(true).is_ok())
        .collect()
}

/// The layout the system is set to, for keymaps that the environment does not choose.
fn system_layout(file: &str) -> (String, String) {
    let value = |key: &str| {
        file.lines()
            .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
            .map(|v| v.trim_matches('"').to_owned())
            .unwrap_or_default()
    };
    (value("XKBLAYOUT"), value("XKBVARIANT"))
}

/// # Safety
/// `keymap` must be a live keymap.
unsafe fn unshifted(xkb: &XkbCommon, keymap: *mut xkb_keymap) -> Vec<(u32, u32)> {
    // SAFETY: the caller guarantees the keymap; `syms` points into it and is read at once.
    unsafe {
        let min = (xkb.xkb_keymap_min_keycode)(keymap);
        let max = (xkb.xkb_keymap_max_keycode)(keymap);
        (min..=max)
            .filter_map(|code| {
                let mut syms = std::ptr::null();
                let count = (xkb.xkb_keymap_key_get_syms_by_level)(keymap, code, 0, 0, &mut syms);
                (count > 0).then(|| (code, *syms))
            })
            .collect()
    }
}

/// The unshifted keysym of every key of the system layout. The compositor's layout is not visible
/// to other programs.
fn keysyms() -> Vec<(u32, u32)> {
    let Some(xkb) = xkbcommon_option() else {
        return Vec::new();
    };
    let chosen = std::env::var_os("XKB_DEFAULT_LAYOUT").is_some();
    let file = fs::read_to_string("/etc/default/keyboard").unwrap_or_default();
    // Empty names leave the choice to xkbcommon, which reads the environment.
    let (layout, variant) = if chosen {
        Default::default()
    } else {
        system_layout(&file)
    };
    let layout = CString::new(layout).unwrap_or_default();
    let variant = CString::new(variant).unwrap_or_default();
    let or_default = |text: &CString| -> *const c_char {
        if text.is_empty() {
            std::ptr::null()
        } else {
            text.as_ptr()
        }
    };
    let names = xkb_rule_names {
        rules: std::ptr::null(),
        model: std::ptr::null(),
        layout: or_default(&layout),
        variant: or_default(&variant),
        options: std::ptr::null(),
    };
    // SAFETY: the context and keymap are checked, used only here and released again; `names` and
    // its strings outlive the call that reads them.
    unsafe {
        let context = (xkb.xkb_context_new)(xkb_context_flags::XKB_CONTEXT_NO_FLAGS);
        if context.is_null() {
            return Vec::new();
        }
        let flags = xkb_keymap_compile_flags::XKB_KEYMAP_COMPILE_NO_FLAGS;
        let keymap = (xkb.xkb_keymap_new_from_names)(context, &names, flags);
        let mut table = Vec::new();
        if !keymap.is_null() {
            table = unshifted(xkb, keymap);
            (xkb.xkb_keymap_unref)(keymap);
        }
        (xkb.xkb_context_unref)(context);
        table
    }
}

fn button(code: KeyCode) -> Option<MouseButton> {
    match code {
        KeyCode::BTN_LEFT => Some(MouseButton::Left),
        KeyCode::BTN_MIDDLE => Some(MouseButton::Middle),
        KeyCode::BTN_RIGHT => Some(MouseButton::Right),
        KeyCode::BTN_SIDE | KeyCode::BTN_EXTRA => Some(MouseButton::Other),
        _ => None,
    }
}

fn convert(
    keyboard: &mut Option<Keyboard>,
    code: KeyCode,
    value: i32,
    pointer: Point,
) -> Option<InputKind> {
    // 2 is the autorepeat.
    if value > 1 {
        return None;
    }
    let pressed = value == 1;
    if let Some(button) = button(code) {
        return Some(InputKind::Button {
            button,
            pressed,
            at: pointer,
        });
    }
    keyboard
        .as_mut()?
        .key(u32::from(code.0) + EVDEV_OFFSET, pressed)
}

/// Reads what is waiting; `false` once the device is gone.
fn drain(device: &mut Device, keyboard: &mut Option<Keyboard>, shared: &Shared) -> bool {
    let events = match device.fetch_events() {
        Ok(events) => events,
        Err(error) => return error.kind() == ErrorKind::WouldBlock,
    };
    for event in events {
        let EventSummary::Key(_, code, value) = event.destructure() else {
            continue;
        };
        if let Some(kind) = convert(keyboard, code, value, shared.pointer()) {
            shared.input(kind);
        }
    }
    true
}

fn run(mut devices: Vec<Device>, mut keyboard: Option<Keyboard>, shared: &Shared) {
    while !shared.stopping() {
        let before = devices.len();
        devices.retain_mut(|device| drain(device, &mut keyboard, shared));
        if devices.len() < before {
            // The removed keyboard will never send its releases.
            shared.release_keys();
            if let Some(keyboard) = &mut keyboard {
                keyboard.reset();
            }
        }
        thread::sleep(POLL);
    }
}

/// The second value says what is missing of what the settings ask for.
pub fn spawn(shared: &Arc<Shared>) -> (Option<JoinHandle<()>>, InputAccess) {
    let keys = shared.settings().keys.show;
    let devices = open_devices(keys);
    if devices.is_empty() {
        return (None, InputAccess::NeedsPermission);
    }
    let keyboard = if keys { Keyboard::new(keysyms()) } else { None };
    let access = if keys && keyboard.is_none() {
        // libxkbcommon is missing, so the keys have no names.
        InputAccess::Unavailable
    } else {
        InputAccess::Available
    };
    let shared = shared.clone();
    let worker = thread::spawn(move || run(devices, keyboard, &shared));
    (Some(worker), access)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_layout_is_read_from_the_keyboard_file() {
        let file = "XKBMODEL=\"pc105\"\nXKBLAYOUT=\"de\"\nXKBVARIANT=\"nodeadkeys\"\n";
        assert_eq!(system_layout(file), ("de".into(), "nodeadkeys".into()));
    }
}
