//! Global hotkeys through the `global-hotkey` crate, behind `ferroshot_app::hotkey::HotkeyBackend`.
//! Wayland offers no way to grab keys, so there the backend is not created and the shortcuts tab says so.

use egui::Context;
use ferroshot_app::hotkey::{Hotkey, HotkeyBackend};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};

pub struct Hotkeys {
    manager: GlobalHotKeyManager,
    /// Command id and the registered key, by command id.
    bound: HashMap<String, HotKey>,
    inbox: Receiver<GlobalHotKeyEvent>,
}

/// Whether the session is Wayland, from `XDG_SESSION_TYPE` and whether `WAYLAND_DISPLAY` is set.
fn is_wayland(session_type: Option<&str>, wayland_display: bool) -> bool {
    session_type.is_some_and(|kind| kind.eq_ignore_ascii_case("wayland")) || wayland_display
}

/// Global hotkeys cannot work here: logs why and returns false.
pub fn unsupported_session() -> bool {
    let session = std::env::var("XDG_SESSION_TYPE").ok();
    let wayland = cfg!(target_os = "linux")
        && is_wayland(
            session.as_deref(),
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
        );
    if wayland {
        log::info!("global hotkeys are not available on Wayland");
    }
    wayland
}

impl Hotkeys {
    pub fn new(ctx: &Context) -> Result<Self, String> {
        let manager = GlobalHotKeyManager::new().map_err(|err| err.to_string())?;
        let (events, inbox) = channel();
        let ctx = ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event| {
            let _ = events.send(event);
            ctx.request_repaint();
        }));
        Ok(Self {
            manager,
            bound: HashMap::new(),
            inbox,
        })
    }

    /// The command ids whose hotkey was pressed since the last call.
    pub fn pressed(&self) -> Vec<String> {
        self.inbox
            .try_iter()
            .filter(|event| event.state == HotKeyState::Pressed)
            .filter_map(|event| self.command_of(event.id))
            .collect()
    }

    fn command_of(&self, hotkey_id: u32) -> Option<String> {
        let found = self.bound.iter().find(|(_, key)| key.id() == hotkey_id);
        found.map(|(command, _)| command.clone())
    }
}

impl HotkeyBackend for Hotkeys {
    fn register(&mut self, id: &str, hotkey: &Hotkey) -> Result<(), String> {
        let key: HotKey = hotkey
            .to_string()
            .parse()
            .map_err(|err: global_hotkey::hotkey::HotKeyParseError| err.to_string())?;
        self.manager.register(key).map_err(|err| err.to_string())?;
        self.bound.insert(id.to_owned(), key);
        Ok(())
    }

    fn unregister(&mut self, id: &str) {
        let Some(key) = self.bound.remove(id) else {
            return;
        };
        if let Err(err) = self.manager.unregister(key) {
            log::warn!("cannot release hotkey of {id}: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wayland_session_is_recognised_by_either_variable() {
        assert!(is_wayland(Some("wayland"), false));
        assert!(is_wayland(Some("Wayland"), false));
        assert!(is_wayland(None, true));
        assert!(!is_wayland(Some("x11"), false));
        assert!(!is_wayland(None, false));
    }

    #[test]
    fn every_default_hotkey_converts_to_a_global_key() {
        for def in crate::command::COMMANDS.iter().filter(|def| def.global) {
            let hotkey: Hotkey = def.default.parse().unwrap();
            assert!(hotkey.to_string().parse::<HotKey>().is_ok(), "{}", def.id);
        }
    }
}
