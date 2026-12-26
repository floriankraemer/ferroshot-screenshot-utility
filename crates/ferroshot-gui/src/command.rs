//! Named commands, their default shortcuts and the user keymap from `settings.toml`.
//!
//! `Command` is the parameterless, user-facing side of [`Action`]: it has a stable id for `[keymap]`,
//! a catalog key for its title and a default shortcut. A command is either a window shortcut, resolved
//! into a [`Keymap`] when the settings change, or a global hotkey the operating system delivers.

use crate::action::{Action, ExportAction, RecordAction};
use eframe::egui::{Context, Event, InputState, Key, KeyboardShortcut, Modifiers};
use ferroshot_app::editor::Tool;
use ferroshot_app::hotkey::Hotkey;
use ferroshot_app::mode::ModeChoice;
use ferroshot_core::capture::CaptureMode;
use std::cmp::Reverse;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    TakeScreenshot,
    CaptureFullScreen,
    CaptureCurrentMonitor,
    CaptureActiveWindow,
    CaptureWindowUnderCursor,
    CaptureRegion,
    Save,
    SaveAs,
    Copy,
    CopyPath,
    OpenFolder,
    Undo,
    Redo,
    Cancel,
    OpenSettings,
    Quit,
    Tool(Tool),
    GlobalCapture,
    GlobalFullScreen,
    GlobalActiveWindow,
    GlobalRegion,
    RecordToggle,
    RecordPause,
    RecordKeys,
    OpenProject,
    GlobalRecordToggle,
    GlobalRecordPause,
    GlobalRecordKeys,
}

pub struct Def {
    pub command: Command,
    /// Name in `[keymap]`.
    pub id: &'static str,
    /// Catalog key of the title.
    pub title: &'static str,
    /// Shortcut text; `ctrl` is the Command key on macOS. Empty for none.
    pub default: &'static str,
    /// Registered with the operating system, so it works while the window is hidden.
    pub global: bool,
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
        global: false,
    }
}

const fn global(
    command: Command,
    id: &'static str,
    title: &'static str,
    default: &'static str,
) -> Def {
    Def {
        global: true,
        ..def(command, id, title, default)
    }
}

pub const COMMANDS: &[Def] = &[
    def(
        Command::TakeScreenshot,
        "take_screenshot",
        "cmd.new_capture",
        "ctrl+n",
    ),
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
    def(Command::SaveAs, "save_as", "cmd.save_as", "ctrl+shift+s"),
    def(Command::Copy, "copy", "cmd.copy", "ctrl+c"),
    def(Command::CopyPath, "copy_path", "cmd.copy_path", ""),
    def(Command::OpenFolder, "open_folder", "cmd.open_folder", ""),
    def(Command::Undo, "undo", "cmd.undo", "ctrl+z"),
    def(Command::Redo, "redo", "cmd.redo", "ctrl+y"),
    def(Command::Cancel, "cancel", "cmd.cancel", "Escape"),
    def(Command::OpenSettings, "settings", "cmd.settings", "ctrl+,"),
    def(Command::Quit, "quit", "cmd.quit", "ctrl+q"),
    def(
        Command::Tool(Tool::Select),
        "tool_select",
        "tool.select",
        "v",
    ),
    def(Command::Tool(Tool::Pen), "tool_pen", "tool.pen", "p"),
    def(
        Command::Tool(Tool::Highlighter),
        "tool_highlighter",
        "tool.highlighter",
        "h",
    ),
    def(Command::Tool(Tool::Line), "tool_line", "tool.line", "l"),
    def(Command::Tool(Tool::Arrow), "tool_arrow", "tool.arrow", "a"),
    def(Command::Tool(Tool::Rect), "tool_rect", "tool.rect", "r"),
    def(
        Command::Tool(Tool::Ellipse),
        "tool_ellipse",
        "tool.ellipse",
        "e",
    ),
    def(Command::Tool(Tool::Text), "tool_text", "tool.text", "t"),
    def(
        Command::Tool(Tool::Marker),
        "tool_marker",
        "tool.marker",
        "m",
    ),
    def(Command::Tool(Tool::Blur), "tool_blur", "tool.blur", "b"),
    def(
        Command::Tool(Tool::Pixelate),
        "tool_pixelate",
        "tool.pixelate",
        "x",
    ),
    def(Command::Tool(Tool::Crop), "tool_crop", "tool.crop", "c"),
    global(
        Command::GlobalCapture,
        "global_capture",
        "command.global_capture",
        "Print",
    ),
    global(
        Command::GlobalFullScreen,
        "global_full_screen",
        "command.global_full_screen",
        "Shift+Print",
    ),
    global(
        Command::GlobalActiveWindow,
        "global_active_window",
        "command.global_active_window",
        ACTIVE_WINDOW_KEY,
    ),
    global(
        Command::GlobalRegion,
        "global_region",
        "command.global_region",
        "Meta+Shift+Print",
    ),
    def(
        Command::RecordToggle,
        "record_toggle",
        "command.record_toggle",
        "ctrl+r",
    ),
    def(
        Command::RecordPause,
        "record_pause",
        "command.record_pause",
        "ctrl+p",
    ),
    def(
        Command::RecordKeys,
        "record_keys",
        "command.record_keys",
        "ctrl+h",
    ),
    def(
        Command::OpenProject,
        "open_project",
        "command.open_project",
        "ctrl+o",
    ),
    global(
        Command::GlobalRecordToggle,
        "global_record_toggle",
        "command.global_record_toggle",
        "Ctrl+Alt+R",
    ),
    global(
        Command::GlobalRecordPause,
        "global_record_pause",
        "command.global_record_pause",
        "Ctrl+Alt+P",
    ),
    global(
        Command::GlobalRecordKeys,
        "global_record_keys",
        "command.global_record_keys",
        "Ctrl+Alt+H",
    ),
];

/// Windows reserves Win+PrintScreen for its own screenshot, so `RegisterHotKey` always refuses it there.
const ACTIVE_WINDOW_KEY: &str = if cfg!(windows) {
    "Ctrl+Print"
} else {
    "Meta+Print"
};

impl Command {
    pub fn from_id(id: &str) -> Option<Self> {
        COMMANDS
            .iter()
            .find(|def| def.id == id)
            .map(|def| def.command)
    }

    pub fn action(self) -> Action {
        match self {
            Self::TakeScreenshot | Self::GlobalCapture => Action::TakeScreenshot,
            Self::CaptureFullScreen | Self::GlobalFullScreen => {
                Action::Capture(CaptureMode::FullScreen)
            }
            Self::CaptureCurrentMonitor => Action::Capture(CaptureMode::CurrentMonitor),
            Self::CaptureActiveWindow | Self::GlobalActiveWindow => {
                Action::Capture(CaptureMode::ActiveWindow)
            }
            Self::CaptureWindowUnderCursor => Action::Capture(CaptureMode::WindowUnderCursor),
            Self::CaptureRegion | Self::GlobalRegion => Action::Capture(ModeChoice::Region.mode()),
            Self::Save => Action::Save,
            Self::SaveAs => Action::SaveAs,
            Self::Copy => Action::CopyToClipboard,
            Self::CopyPath => Action::CopyPath,
            Self::OpenFolder => Action::OpenFolder,
            Self::Undo => Action::Undo,
            Self::Redo => Action::Redo,
            Self::Cancel => Action::Cancel,
            Self::OpenSettings => Action::OpenSettings,
            Self::Quit => Action::Quit,
            Self::Tool(tool) => Action::SelectTool(tool),
            Self::RecordToggle | Self::GlobalRecordToggle => Action::Record(RecordAction::Toggle),
            Self::RecordPause | Self::GlobalRecordPause => {
                Action::Record(RecordAction::TogglePause)
            }
            Self::RecordKeys | Self::GlobalRecordKeys => Action::Record(RecordAction::ToggleKeys),
            Self::OpenProject => Action::Export(ExportAction::Browse),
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

/// Key names are case sensitive in egui; `escape` is accepted for `Escape`.
fn key_named(name: &str) -> Option<Key> {
    Key::from_name(name).or_else(|| {
        let mut letters = name.chars();
        let first = letters.next()?.to_uppercase();
        Key::from_name(&format!("{first}{}", letters.as_str().to_lowercase()))
    })
}

/// Parses text such as `ctrl+shift+s`.
fn parse_shortcut(text: &str) -> Option<KeyboardShortcut> {
    let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let key = key_named(parts.pop()?)?;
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

fn effective<'a>(def: &'a Def, overrides: &'a BTreeMap<String, String>) -> &'a str {
    overrides.get(def.id).map_or(def.default, String::as_str)
}

/// The text of every global hotkey, defaults with the user's entries laid over them; unbound ones are left out.
pub fn global_texts(overrides: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    COMMANDS
        .iter()
        .filter(|def| def.global)
        .map(|def| (def.id, effective(def, overrides).trim()))
        .filter(|(_, text)| !text.is_empty())
        .map(|(id, text)| (id.to_owned(), text.to_owned()))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingError {
    Invalid,
    /// The title key of the command that has the shortcut already.
    Conflict(&'static str),
}

#[derive(PartialEq)]
enum Binding {
    Window(KeyboardShortcut),
    Global(Hotkey),
}

impl Binding {
    fn parse(def: &Def, text: &str) -> Option<Self> {
        if def.global {
            return text.parse().ok().map(Self::Global);
        }
        parse_shortcut(text).map(Self::Window)
    }
}

/// Whether `text` can be the shortcut of `def` next to the other commands. An empty text unbinds.
pub fn check(
    def: &Def,
    text: &str,
    overrides: &BTreeMap<String, String>,
) -> Result<(), BindingError> {
    if text.trim().is_empty() {
        return Ok(());
    }
    let wanted = Binding::parse(def, text).ok_or(BindingError::Invalid)?;
    let same_scope = COMMANDS
        .iter()
        .filter(|other| other.global == def.global && other.id != def.id);
    let clash = same_scope
        .filter(|other| !effective(other, overrides).trim().is_empty())
        .find(|other| Binding::parse(other, effective(other, overrides)).as_ref() == Some(&wanted));
    clash.map_or(Ok(()), |other| Err(BindingError::Conflict(other.title)))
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
            .filter(|def| !def.global)
            .filter_map(|def| Self::bind(def, overrides))
            .collect();
        bindings.sort_by_key(|(shortcut, _)| Reverse(modifier_count(shortcut)));
        Self { bindings }
    }

    fn bind(
        def: &Def,
        overrides: &BTreeMap<String, String>,
    ) -> Option<(KeyboardShortcut, Command)> {
        let text = effective(def, overrides);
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
    /// Nothing is pressed while a text field has the keyboard.
    pub fn pressed(&self, ctx: &Context) -> Option<Command> {
        if ctx.egui_wants_keyboard_input() {
            return None;
        }
        ctx.input_mut(|input| {
            self.bindings
                .iter()
                .find(|(shortcut, _)| consume(input, shortcut))
                .map(|(_, command)| *command)
        })
    }
}

/// The window backend turns the platform's copy and cut keys into events of their own, so no key press
/// arrives for them. Ctrl+Insert is such a copy key too, but the backend only knows it on Windows.
fn consume(input: &mut InputState, shortcut: &KeyboardShortcut) -> bool {
    if input.consume_shortcut(shortcut) {
        return true;
    }
    if shortcut.modifiers != Modifiers::COMMAND {
        return false;
    }
    match shortcut.logical_key {
        Key::C => {
            consume_event(input, &Event::Copy) || input.consume_key(Modifiers::COMMAND, Key::Insert)
        }
        Key::X => consume_event(input, &Event::Cut),
        _ => false,
    }
}

fn consume_event(input: &mut InputState, wanted: &Event) -> bool {
    let before = input.events.len();
    input.events.retain(|event| event != wanted);
    input.events.len() != before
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

    fn global_ids() -> Vec<Command> {
        let globals = COMMANDS.iter().filter(|def| def.global);
        globals.map(|def| def.command).collect()
    }

    fn def_of(id: &str) -> &'static Def {
        COMMANDS.iter().find(|def| def.id == id).unwrap()
    }

    #[test]
    fn every_default_shortcut_parses_and_has_a_catalog_title() {
        for def in COMMANDS {
            let parsed = Binding::parse(def, def.default);
            assert!(def.default.is_empty() || parsed.is_some(), "{}", def.id);
            assert_ne!(ferroshot_app::i18n::t(def.title), def.title, "{}", def.id);
        }
    }

    #[test]
    fn tool_commands_are_titled_like_the_tool() {
        for def in COMMANDS {
            if let Command::Tool(tool) = def.command {
                assert_eq!(def.title, tool.label_key());
            }
        }
    }

    #[test]
    fn ids_are_unique_and_resolve_to_their_command() {
        for def in COMMANDS {
            assert_eq!(Command::from_id(def.id), Some(def.command));
        }
    }

    #[test]
    fn default_shortcuts_do_not_collide() {
        for def in COMMANDS {
            assert_eq!(
                check(def, def.default, &BTreeMap::new()),
                Ok(()),
                "{}",
                def.id
            );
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
    fn key_names_are_accepted_in_any_case() {
        assert!(parse_shortcut("ctrl+escape").is_some());
        assert!(parse_shortcut("CTRL+Enter").is_some());
        assert!(parse_shortcut("ctrl+f1").is_some());
        assert!(parse_shortcut("ctrl+nonsense").is_none());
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

    #[test]
    fn global_hotkeys_stay_out_of_the_window_keymap() {
        let keymap = Keymap::resolve(&BTreeMap::new());
        assert!(
            keymap
                .bindings
                .iter()
                .all(|(_, c)| !global_ids().contains(c))
        );
        let texts = global_texts(&overrides(&[("global_region", "")]));
        assert_eq!(texts.len(), 6);
        assert_eq!(texts["global_capture"], "Print");
    }

    #[test]
    fn a_shortcut_is_checked_for_syntax_and_conflicts() {
        let none = BTreeMap::new();
        assert_eq!(
            check(def_of("save"), "ctrl+nonsense", &none),
            Err(BindingError::Invalid)
        );
        assert_eq!(
            check(def_of("save"), "ctrl+z", &none),
            Err(BindingError::Conflict("cmd.undo"))
        );
        assert_eq!(check(def_of("save"), "", &none), Ok(()));
        assert_eq!(check(def_of("global_capture"), "Ctrl+Alt+K", &none), Ok(()));
        let taken = overrides(&[("global_capture", "Ctrl+Alt+K")]);
        assert_eq!(
            check(def_of("global_region"), "ctrl+alt+k", &taken),
            Err(BindingError::Conflict("command.global_capture"))
        );
    }

    #[test]
    fn window_and_global_shortcuts_do_not_conflict_with_each_other() {
        let none = BTreeMap::new();
        assert_eq!(check(def_of("global_capture"), "ctrl+s", &none), Ok(()));
    }

    #[test]
    fn region_commands_ask_for_an_interactive_region() {
        let Action::Capture(mode) = Command::GlobalRegion.action() else {
            panic!("a capture action is expected");
        };
        assert!(ferroshot_app::mode::is_interactive(&mode));
    }
}
