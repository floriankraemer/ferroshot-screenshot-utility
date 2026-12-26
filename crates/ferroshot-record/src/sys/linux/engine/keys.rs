//! Key codes to keycap labels and modifier state, shared by the X11 and evdev input.

use crate::{InputKind, Modifiers};
use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use xkbcommon_dl::{XkbCommon, xkbcommon_option};

/// X11 and xkbcommon number keys 8 above evdev.
pub const EVDEV_OFFSET: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modifier {
    AltGr,
    Ctrl,
    Alt,
    Shift,
    Meta,
}

fn modifier(name: &str) -> Option<Modifier> {
    match name {
        "Control_L" | "Control_R" => Some(Modifier::Ctrl),
        // The right Alt key counts as AltGr even where the known layout says Alt: the active layout
        // may differ from it, and typed text must never look like a shortcut.
        "ISO_Level3_Shift" | "Mode_switch" | "Alt_R" => Some(Modifier::AltGr),
        "Alt_L" | "Meta_L" | "Meta_R" => Some(Modifier::Alt),
        "Shift_L" | "Shift_R" => Some(Modifier::Shift),
        "Super_L" | "Super_R" => Some(Modifier::Meta),
        _ => None,
    }
}

/// The keycap text of a key, from its keysym name and character.
fn label(name: &str, character: Option<char>) -> String {
    let named = match name {
        "Return" | "KP_Enter" => "Enter",
        "Escape" => "Esc",
        "space" => "Space",
        "BackSpace" => "Backspace",
        "Prior" => "PgUp",
        "Next" => "PgDn",
        "ISO_Left_Tab" => "Tab",
        _ => "",
    };
    if !named.is_empty() {
        return named.into();
    }
    match character.filter(|c| !c.is_control() && !c.is_whitespace()) {
        Some(printable) => printable.to_uppercase().collect(),
        None => name.trim_start_matches("KP_").replace('_', " "),
    }
}

fn keysym_name(xkb: &XkbCommon, keysym: u32) -> Option<String> {
    let mut buffer = [0; 64];
    // SAFETY: the buffer length is passed along and the result is NUL terminated on success.
    let written = unsafe { (xkb.xkb_keysym_get_name)(keysym, buffer.as_mut_ptr(), buffer.len()) };
    if written <= 0 {
        return None;
    }
    // SAFETY: xkbcommon wrote a NUL terminated string into the buffer.
    let name = unsafe { CStr::from_ptr(buffer.as_ptr()) };
    Some(name.to_string_lossy().into_owned())
}

struct Key {
    label: String,
    modifier: Option<Modifier>,
    /// Produces a character, which AltGr may change.
    text: bool,
}

/// AltGr composes text, so a text key typed with it carries neither Ctrl nor Alt and can never
/// pass for a shortcut.
fn shortcut_modifiers(mut held: Modifiers, alt_gr: bool, text: bool) -> Modifiers {
    if alt_gr && text {
        held.ctrl = false;
        held.alt = false;
    }
    held
}

/// Which key events leave the input thread. A press passes only if it is allowed, a release only
/// if its press passed, and it carries the modifiers of that press.
#[derive(Default)]
pub struct Forwarded {
    pressed: HashMap<String, Modifiers>,
}

impl Forwarded {
    pub fn pass(
        &mut self,
        allowed: impl FnOnce(&InputKind) -> bool,
        kind: InputKind,
    ) -> Option<InputKind> {
        let InputKind::Key {
            label,
            modifiers,
            pressed,
        } = &kind
        else {
            return Some(kind);
        };
        if !pressed {
            let modifiers = self.pressed.remove(label)?;
            return Some(release(label.clone(), modifiers));
        }
        if !allowed(&kind) {
            return None;
        }
        self.pressed.insert(label.clone(), *modifiers);
        Some(kind)
    }

    /// Releases for every key still down, for when its real release may never arrive.
    pub fn release_all(&mut self) -> Vec<InputKind> {
        self.pressed
            .drain()
            .map(|(label, modifiers)| release(label, modifiers))
            .collect()
    }
}

fn release(label: String, modifiers: Modifiers) -> InputKind {
    InputKind::Key {
        label,
        modifiers,
        pressed: false,
    }
}

/// Holds no typed text: only the layout table and the held modifier keys.
pub struct Keyboard {
    keys: HashMap<u32, Key>,
    held: HashSet<u32>,
}

impl Keyboard {
    /// `keysyms` maps X key codes to the unshifted keysym. `None` without libxkbcommon.
    pub fn new(keysyms: impl IntoIterator<Item = (u32, u32)>) -> Option<Self> {
        let xkb = xkbcommon_option()?;
        let key = |keysym| {
            let name = keysym_name(xkb, keysym)?;
            // SAFETY: a pure table lookup.
            let code = unsafe { (xkb.xkb_keysym_to_utf32)(keysym) };
            let character = char::from_u32(code).filter(|c| *c != '\0');
            Some(Key {
                label: label(&name, character),
                modifier: modifier(&name),
                text: character.is_some_and(|c| !c.is_control() && !c.is_whitespace()),
            })
        };
        let keys = keysyms
            .into_iter()
            .filter(|(_, keysym)| *keysym != 0)
            .filter_map(|(code, keysym)| Some((code, key(keysym)?)))
            .collect();
        Some(Self {
            keys,
            held: HashSet::new(),
        })
    }

    fn holds(&self, wanted: Modifier) -> bool {
        self.held.iter().any(|code| {
            self.keys
                .get(code)
                .is_some_and(|k| k.modifier == Some(wanted))
        })
    }

    fn modifiers(&self) -> Modifiers {
        let held = |wanted| self.holds(wanted);
        Modifiers {
            ctrl: held(Modifier::Ctrl),
            alt: held(Modifier::Alt),
            shift: held(Modifier::Shift),
            meta: held(Modifier::Meta),
        }
    }

    /// The event of a key, or `None` for modifiers and unknown keys.
    pub fn key(&mut self, code: u32, pressed: bool) -> Option<InputKind> {
        let key = self.keys.get(&code)?;
        if key.modifier.is_some() {
            if pressed {
                self.held.insert(code);
            } else {
                self.held.remove(&code);
            }
            return None;
        }
        let alt_gr = self.holds(Modifier::AltGr);
        Some(InputKind::Key {
            label: key.label.clone(),
            modifiers: shortcut_modifiers(self.modifiers(), alt_gr, key.text),
            pressed,
        })
    }

    /// Forgets the held modifiers, after their releases may have been missed.
    pub fn reset(&mut self) {
        self.held.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_keycap_text() {
        assert_eq!(label("a", Some('a')), "A");
        assert_eq!(label("Return", Some('\r')), "Enter");
        assert_eq!(label("F5", None), "F5");
        assert_eq!(label("KP_Home", None), "Home");
    }

    fn key(label: &str, ctrl: bool, pressed: bool) -> InputKind {
        InputKind::Key {
            label: label.into(),
            modifiers: Modifiers {
                ctrl,
                ..Modifiers::default()
            },
            pressed,
        }
    }

    #[test]
    fn alt_gr_text_never_looks_like_a_shortcut() {
        let held = Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::default()
        };
        assert_eq!(shortcut_modifiers(held, true, true), Modifiers::default());
        assert_eq!(shortcut_modifiers(held, true, false), held);
        assert_eq!(shortcut_modifiers(held, false, true), held);
    }

    #[test]
    fn a_release_follows_only_a_forwarded_press() {
        let mut forwarded = Forwarded::default();
        assert_eq!(forwarded.pass(|_| false, key("A", false, true)), None);
        assert_eq!(forwarded.pass(|_| true, key("A", false, false)), None);
        assert!(forwarded.pass(|_| true, key("C", true, true)).is_some());
        // Ctrl was let go first.
        let release = forwarded.pass(|_| false, key("C", false, false));
        assert_eq!(release, Some(key("C", true, false)));
        forwarded.pass(|_| true, key("V", true, true));
        assert_eq!(forwarded.release_all(), [key("V", true, false)]);
        assert!(forwarded.release_all().is_empty());
    }

    #[test]
    fn modifiers_are_tracked_and_not_reported_as_keys() {
        const CONTROL_L: u32 = 0xffe3;
        let Some(mut keyboard) = Keyboard::new([(37, CONTROL_L), (38, u32::from('c'))]) else {
            return;
        };
        assert_eq!(keyboard.key(37, true), None);
        let Some(InputKind::Key { modifiers, .. }) = keyboard.key(38, true) else {
            panic!("expected a key event");
        };
        assert!(modifiers.ctrl);
    }
}
