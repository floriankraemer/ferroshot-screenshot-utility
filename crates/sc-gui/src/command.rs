//! Named commands, their default shortcuts and the user keymap from `settings.toml`.
//!
//! `Command` is the parameterless, user-facing side of [`Action`]: it has a stable id for `[keymap]`,
//! a catalog key for its title and a default shortcut. The resolved keymap is built when the settings
//! change, never per frame.

use crate::action::Action;
use eframe::egui::{Context, Key, KeyboardShortcut, Modifiers};
use sc_core::capture::CaptureMode;
use std::cmp::Reverse;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    CaptureFullScreen,
    CaptureCurrentMonitor,
    CaptureActiveWindow,
    CaptureWindowUnderCursor,
    CaptureRegion,
    Save,
    Copy,
    Undo,
    Redo,
    OpenSettings,
    Quit,
}

pub struct Def {
    pub command: Command,
    /// Name in `[keymap]`.
    pub id: &'static str,
    /// Catalog key of the title.
    pub title: &'static str,
    /// Shortcut text; `ctrl` is the Command key on macOS. Empty for none.
    pub default: &'static str,
}

const fn def(
    command: Command,
    id: &'static str,
    title: &'static str,
    default: &'static str,
) -> Def {
    Def {
        command,
        id,
        title,
        default,
    }
}

pub const COMMANDS: &[Def] = &[
    def(
        Command::CaptureFullScreen,
        "capture_full_screen",
        "cmd.capture_full_screen",
        "ctrl+1",
    ),
    def(
        Command::CaptureCurrentMonitor,
        "capture_current_monitor",
        "cmd.capture_current_monitor",
        "ctrl+2",
    ),
    def(
        Command::CaptureActiveWindow,
        "capture_active_window",
        "cmd.capture_active_window",
        "ctrl+3",
    ),
    def(
        Command::CaptureWindowUnderCursor,
        "capture_window_under_cursor",
        "cmd.capture_window_under_cursor",
        "ctrl+4",
    ),
    def(
        Command::CaptureRegion,
        "capture_region",
        "cmd.capture_region",
        "ctrl+5",
    ),
    def(Command::Save, "save", "cmd.save", "ctrl+s"),
    def(Command::Copy, "copy", "cmd.copy", "ctrl+c"),
    def(Command::Undo, "undo", "cmd.undo", "ctrl+z"),
    def(Command::Redo, "redo", "cmd.redo", "ctrl+shift+z"),
    def(Command::OpenSettings, "settings", "cmd.settings", "ctrl+,"),
    def(Command::Quit, "quit", "cmd.quit", "ctrl+q"),
];

/// The commands that take a screenshot, in the order the capture buttons show them.
pub const CAPTURES: [Command; 5] = [
    Command::CaptureFullScreen,
    Command::CaptureCurrentMonitor,
    Command::CaptureActiveWindow,
    Command::CaptureWindowUnderCursor,
    Command::CaptureRegion,
];

impl Command {
    pub fn def(self) -> &'static Def {
        COMMANDS
            .iter()
            .find(|def| def.command == self)
            .expect("every command is listed in COMMANDS")
    }

    pub fn action(self) -> Action {
        match self {
            Self::CaptureFullScreen => Action::Capture(CaptureMode::FullScreen),
            Self::CaptureCurrentMonitor => Action::Capture(CaptureMode::CurrentMonitor),
            Self::CaptureActiveWindow => Action::Capture(CaptureMode::ActiveWindow),
            Self::CaptureWindowUnderCursor => Action::Capture(CaptureMode::WindowUnderCursor),
            Self::CaptureRegion => Action::SelectRegion,
            Self::Save => Action::Save,
            Self::Copy => Action::CopyToClipboard,
            Self::Undo => Action::Undo,
            Self::Redo => Action::Redo,
            Self::OpenSettings => Action::OpenSettings,
            Self::Quit => Action::Quit,
        }
    }
}

fn modifier(name: &str) -> Option<Modifiers> {
    match name.to_ascii_lowercase().as_str() {
        "ctrl" | "cmd" | "command" => Some(Modifiers::COMMAND),
        "shift" => Some(Modifiers::SHIFT),
        "alt" => Some(Modifiers::ALT),
        _ => None,
    }
}

/// Parses text such as `ctrl+shift+s`.
fn parse_shortcut(text: &str) -> Option<KeyboardShortcut> {
    let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let key = Key::from_name(parts.pop()?)?;
    let mut modifiers = Modifiers::NONE;
    for part in parts {
        modifiers |= modifier(part)?;
    }
    Some(KeyboardShortcut::new(modifiers, key))
}

fn modifier_count(shortcut: &KeyboardShortcut) -> usize {
    let m = shortcut.modifiers;
    [m.shift, m.alt, m.command]
        .into_iter()
        .filter(|on| *on)
        .count()
}

/// Shortcuts with more modifiers first, so `ctrl+shift+z` is not taken for `ctrl+z`.
pub struct Keymap {
    bindings: Vec<(KeyboardShortcut, Command)>,
}

impl Keymap {
    /// Defaults with the user's `[keymap]` laid over them. A bad entry is logged and keeps no binding.
    pub fn resolve(overrides: &BTreeMap<String, String>) -> Self {
        let mut bindings: Vec<_> = COMMANDS
            .iter()
            .filter_map(|def| Self::bind(def, overrides))
            .collect();
        bindings.sort_by_key(|(shortcut, _)| Reverse(modifier_count(shortcut)));
        Self { bindings }
    }

    fn bind(
        def: &Def,
        overrides: &BTreeMap<String, String>,
    ) -> Option<(KeyboardShortcut, Command)> {
        let text = overrides.get(def.id).map_or(def.default, String::as_str);
        if text.trim().is_empty() {
            return None;
        }
        let shortcut = parse_shortcut(text);
        if shortcut.is_none() {
            log::warn!("keymap: cannot read shortcut {text:?} of {}", def.id);
        }
        Some((shortcut?, def.command))
    }

    /// The command whose shortcut was pressed this frame; the key press is consumed.
    pub fn pressed(&self, ctx: &Context) -> Option<Command> {
        ctx.input_mut(|input| {
            self.bindings
                .iter()
                .find(|(shortcut, _)| input.consume_shortcut(shortcut))
                .map(|(_, command)| *command)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command_for(keymap: &Keymap, shortcut: &KeyboardShortcut) -> Option<Command> {
        keymap
            .bindings
            .iter()
            .find(|(bound, _)| bound == shortcut)
            .map(|(_, command)| *command)
    }

    fn overrides(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn every_default_shortcut_parses_and_has_a_catalog_title() {
        for def in COMMANDS {
            assert!(parse_shortcut(def.default).is_some(), "{}", def.id);
            assert_ne!(sc_app::i18n::t(def.title), def.title, "{}", def.id);
        }
    }

    #[test]
    fn every_command_has_a_definition() {
        for command in CAPTURES {
            assert_eq!(command.def().command, command);
        }
    }

    #[test]
    fn overrides_rebind_and_unbind() {
        let keymap = Keymap::resolve(&overrides(&[("save", "ctrl+alt+s"), ("quit", "")]));
        let rebound = parse_shortcut("ctrl+alt+s").unwrap();
        assert_eq!(command_for(&keymap, &rebound), Some(Command::Save));
        let old = parse_shortcut("ctrl+s").unwrap();
        assert_eq!(command_for(&keymap, &old), None);
        let quit = parse_shortcut("ctrl+q").unwrap();
        assert_eq!(command_for(&keymap, &quit), None);
    }

    #[test]
    fn a_bad_entry_is_skipped() {
        let keymap = Keymap::resolve(&overrides(&[("save", "hyper+nonsense")]));
        let default = parse_shortcut("ctrl+s").unwrap();
        assert_eq!(command_for(&keymap, &default), None);
    }

    #[test]
    fn more_specific_shortcuts_are_tried_first() {
        let keymap = Keymap::resolve(&BTreeMap::new());
        let first = keymap.bindings.first().map(|(s, _)| modifier_count(s));
        assert_eq!(first, Some(2));
    }
}
