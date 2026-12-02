//! Global shortcut specs such as `ctrl+shift+PrintScreen`, a registry that detects conflicts,
//! and the port the GUI implements to register them with the OS.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HotkeyError {
    Empty,
    NoKey,
    MultipleKeys,
    DuplicateModifier(&'static str),
    UnknownKey(String),
}

impl fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("the shortcut is empty"),
            Self::NoKey => f.write_str("the shortcut has modifiers but no key"),
            Self::MultipleKeys => f.write_str("a shortcut has exactly one key"),
            Self::DuplicateModifier(name) => write!(f, "modifier {name} appears twice"),
            Self::UnknownKey(key) => write!(f, "unknown key '{key}'"),
        }
    }
}

impl std::error::Error for HotkeyError {}

/// A modifier set plus one key in canonical spelling (`A`, `F5`, `PrintScreen`, `Space`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Hotkey {
    pub modifiers: Modifiers,
    pub key: String,
}

const NAMED_KEYS: &[(&str, &[&str])] = &[
    ("PrintScreen", &["printscreen", "print", "prtsc", "prtscr"]),
    ("Space", &["space"]),
    ("Enter", &["enter", "return"]),
    ("Escape", &["escape", "esc"]),
    ("Tab", &["tab"]),
    ("Backspace", &["backspace"]),
    ("Delete", &["delete", "del"]),
    ("Insert", &["insert", "ins"]),
    ("Home", &["home"]),
    ("End", &["end"]),
    ("PageUp", &["pageup", "pgup"]),
    ("PageDown", &["pagedown", "pgdn"]),
    ("Up", &["up"]),
    ("Down", &["down"]),
    ("Left", &["left"]),
    ("Right", &["right"]),
];

const MAX_FUNCTION_KEY: u8 = 24;

#[derive(Clone, Copy)]
enum Modifier {
    Ctrl,
    Shift,
    Alt,
    Meta,
}

impl Modifier {
    fn parse(token: &str) -> Option<Self> {
        match token {
            "ctrl" | "control" => Some(Self::Ctrl),
            "shift" => Some(Self::Shift),
            "alt" | "option" => Some(Self::Alt),
            "meta" | "super" | "win" | "cmd" | "command" => Some(Self::Meta),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Ctrl => "Ctrl",
            Self::Shift => "Shift",
            Self::Alt => "Alt",
            Self::Meta => "Meta",
        }
    }

    fn flag(self, modifiers: &mut Modifiers) -> &mut bool {
        match self {
            Self::Ctrl => &mut modifiers.ctrl,
            Self::Shift => &mut modifiers.shift,
            Self::Alt => &mut modifiers.alt,
            Self::Meta => &mut modifiers.meta,
        }
    }
}

fn canonical_key(token: &str) -> Result<String, HotkeyError> {
    let lower = token.to_ascii_lowercase();
    let named = NAMED_KEYS
        .iter()
        .find(|(_, aliases)| aliases.contains(&lower.as_str()));
    if let Some((name, _)) = named {
        return Ok((*name).to_owned());
    }
    if let Some(n) = function_key(&lower) {
        return Ok(format!("F{n}"));
    }
    let mut chars = token.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => Ok(c.to_ascii_uppercase().to_string()),
        _ => Err(HotkeyError::UnknownKey(token.to_owned())),
    }
}

fn function_key(lower: &str) -> Option<u8> {
    let n: u8 = lower.strip_prefix('f')?.parse().ok()?;
    (1..=MAX_FUNCTION_KEY).contains(&n).then_some(n)
}

impl FromStr for Hotkey {
    type Err = HotkeyError;

    fn from_str(text: &str) -> Result<Self, HotkeyError> {
        if text.trim().is_empty() {
            return Err(HotkeyError::Empty);
        }
        let mut modifiers = Modifiers::default();
        let mut key = None;
        for token in text.split('+').map(str::trim) {
            match Modifier::parse(&token.to_ascii_lowercase()) {
                Some(m) => set_once(m.flag(&mut modifiers), m.name())?,
                None if key.is_some() => return Err(HotkeyError::MultipleKeys),
                None => key = Some(canonical_key(token)?),
            }
        }
        let key = key.ok_or(HotkeyError::NoKey)?;
        Ok(Self { modifiers, key })
    }
}

fn set_once(flag: &mut bool, name: &'static str) -> Result<(), HotkeyError> {
    if *flag {
        return Err(HotkeyError::DuplicateModifier(name));
    }
    *flag = true;
    Ok(())
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = &self.modifiers;
        let parts = [
            (m.ctrl, "Ctrl"),
            (m.shift, "Shift"),
            (m.alt, "Alt"),
            (m.meta, "Meta"),
        ];
        for (_, name) in parts.iter().filter(|(on, _)| *on) {
            write!(f, "{name}+")?;
        }
        f.write_str(&self.key)
    }
}

/// Registers shortcuts with the operating system. The GUI picks the implementation per platform.
pub trait HotkeyBackend {
    fn register(&mut self, id: &str, hotkey: &Hotkey) -> Result<(), String>;
    fn unregister(&mut self, id: &str);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub hotkey: Hotkey,
    pub first: String,
    pub second: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisterFailure {
    pub id: String,
    pub hotkey: Hotkey,
    pub reason: String,
}

/// Command id to shortcut. Binding a shortcut that another command owns is refused.
#[derive(Clone, Debug, Default)]
pub struct HotkeyRegistry {
    bindings: BTreeMap<String, Hotkey>,
}

impl HotkeyRegistry {
    /// Returns the id that already owns `hotkey` instead of binding it.
    pub fn bind(&mut self, id: &str, hotkey: Hotkey) -> Result<(), Conflict> {
        let owner = self.owner(&hotkey).filter(|owner| *owner != id);
        if let Some(owner) = owner {
            return Err(Conflict {
                hotkey,
                first: owner.to_owned(),
                second: id.to_owned(),
            });
        }
        self.bindings.insert(id.to_owned(), hotkey);
        Ok(())
    }

    pub fn unbind(&mut self, id: &str) -> Option<Hotkey> {
        self.bindings.remove(id)
    }

    pub fn get(&self, id: &str) -> Option<&Hotkey> {
        self.bindings.get(id)
    }

    pub fn owner(&self, hotkey: &Hotkey) -> Option<&str> {
        let found = self.bindings.iter().find(|(_, bound)| *bound == hotkey);
        found.map(|(id, _)| id.as_str())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Hotkey)> {
        self.bindings
            .iter()
            .map(|(id, hotkey)| (id.as_str(), hotkey))
    }

    /// Builds the registry from the `[keymap]` of the settings. Empty texts are unbound commands;
    /// invalid or conflicting entries are skipped and reported.
    pub fn from_keymap(keymap: &BTreeMap<String, String>) -> (Self, Vec<(String, KeymapIssue)>) {
        let mut registry = Self::default();
        let mut issues = Vec::new();
        for (id, text) in keymap.iter().filter(|(_, text)| !text.trim().is_empty()) {
            if let Err(issue) = registry.bind_text(id, text) {
                issues.push((id.clone(), issue));
            }
        }
        (registry, issues)
    }

    fn bind_text(&mut self, id: &str, text: &str) -> Result<(), KeymapIssue> {
        let hotkey = text.parse().map_err(KeymapIssue::Invalid)?;
        self.bind(id, hotkey).map_err(KeymapIssue::Conflict)
    }

    /// Registers every binding; the ones the OS refuses are reported and the rest stay registered.
    pub fn register_all(&self, backend: &mut dyn HotkeyBackend) -> Vec<RegisterFailure> {
        let attempts = self.bindings.iter().map(|(id, hotkey)| {
            let result = backend.register(id, hotkey);
            (id, hotkey, result)
        });
        attempts
            .filter_map(|(id, hotkey, result)| {
                result.err().map(|reason| RegisterFailure {
                    id: id.clone(),
                    hotkey: hotkey.clone(),
                    reason,
                })
            })
            .collect()
    }

    pub fn unregister_all(&self, backend: &mut dyn HotkeyBackend) {
        self.bindings.keys().for_each(|id| backend.unregister(id));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeymapIssue {
    Invalid(HotkeyError),
    Conflict(Conflict),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> Hotkey {
        text.parse().unwrap()
    }

    #[test]
    fn parses_modifiers_in_any_order_case_and_alias() {
        let parsed = key("Shift + CTRL+prtsc");
        assert_eq!(parsed, key("ctrl+shift+PrintScreen"));
        assert_eq!(parsed.to_string(), "Ctrl+Shift+PrintScreen");
        assert_eq!(key("cmd+s").to_string(), "Meta+S");
        assert_eq!(key("alt+f12").to_string(), "Alt+F12");
        assert_eq!(key("Print").to_string(), "PrintScreen");
        assert_eq!(key("esc").key, "Escape");
    }

    #[test]
    fn display_round_trips() {
        for text in ["Ctrl+Alt+Delete", "Shift+Meta+4", "F5", "Ctrl+Space"] {
            assert_eq!(key(text).to_string(), text);
        }
    }

    #[test]
    fn rejects_malformed_specs() {
        assert_eq!("".parse::<Hotkey>(), Err(HotkeyError::Empty));
        assert_eq!("  ".parse::<Hotkey>(), Err(HotkeyError::Empty));
        assert_eq!("ctrl+shift".parse::<Hotkey>(), Err(HotkeyError::NoKey));
        assert_eq!("ctrl+a+b".parse::<Hotkey>(), Err(HotkeyError::MultipleKeys));
        assert_eq!(
            "ctrl+control+a".parse::<Hotkey>(),
            Err(HotkeyError::DuplicateModifier("Ctrl"))
        );
        assert_eq!(
            "ctrl+f25".parse::<Hotkey>(),
            Err(HotkeyError::UnknownKey("f25".into()))
        );
        assert_eq!(
            "ctrl++".parse::<Hotkey>(),
            Err(HotkeyError::UnknownKey(String::new()))
        );
        assert!("ctrl+ä".parse::<Hotkey>().is_err());
    }

    #[test]
    fn a_shortcut_cannot_be_bound_twice_but_can_be_rebound_by_its_owner() {
        let mut registry = HotkeyRegistry::default();
        registry.bind("full", key("ctrl+p")).unwrap();
        let conflict = registry.bind("region", key("CTRL+P")).unwrap_err();
        assert_eq!(
            (conflict.first.as_str(), conflict.second.as_str()),
            ("full", "region")
        );
        assert!(registry.bind("full", key("ctrl+p")).is_ok());
        assert!(registry.bind("full", key("ctrl+o")).is_ok());
        assert!(registry.bind("region", key("ctrl+p")).is_ok());
        assert_eq!(registry.owner(&key("ctrl+p")), Some("region"));
    }

    #[test]
    fn keymap_loading_skips_empty_invalid_and_conflicting_entries() {
        let keymap: BTreeMap<String, String> = [
            ("a", "ctrl+1"),
            ("b", "ctrl+1"),
            ("c", ""),
            ("d", "ctrl+shift"),
            ("e", "alt+2"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
        let (registry, issues) = HotkeyRegistry::from_keymap(&keymap);
        assert_eq!(
            registry.iter().map(|(id, _)| id).collect::<Vec<_>>(),
            ["a", "e"]
        );
        assert_eq!(issues.len(), 2);
        assert!(matches!(&issues[0], (id, KeymapIssue::Conflict(_)) if id == "b"));
        assert!(matches!(&issues[1], (id, KeymapIssue::Invalid(HotkeyError::NoKey)) if id == "d"));
    }

    #[derive(Default)]
    struct Fake {
        registered: Vec<String>,
        refuse: Option<String>,
    }

    impl HotkeyBackend for Fake {
        fn register(&mut self, id: &str, _: &Hotkey) -> Result<(), String> {
            if self.refuse.as_deref() == Some(id) {
                return Err("taken by the desktop".into());
            }
            self.registered.push(id.to_owned());
            Ok(())
        }

        fn unregister(&mut self, id: &str) {
            self.registered.retain(|r| r != id);
        }
    }

    #[test]
    fn registration_reports_refusals_and_keeps_the_rest() {
        let mut registry = HotkeyRegistry::default();
        registry.bind("a", key("ctrl+1")).unwrap();
        registry.bind("b", key("ctrl+2")).unwrap();
        let mut backend = Fake {
            refuse: Some("a".into()),
            ..Fake::default()
        };
        let failures = registry.register_all(&mut backend);
        assert_eq!(backend.registered, ["b"]);
        assert_eq!(failures.len(), 1);
        assert_eq!(
            (failures[0].id.as_str(), failures[0].reason.as_str()),
            ("a", "taken by the desktop")
        );
        registry.unregister_all(&mut backend);
        assert!(backend.registered.is_empty());
        assert_eq!(registry.unbind("a"), Some(key("ctrl+1")));
        assert_eq!(registry.get("a"), None);
    }
}
