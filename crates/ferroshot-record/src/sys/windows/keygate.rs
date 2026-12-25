//! Which key events may leave the hook. Pure, so the privacy rules are testable without Windows.

use crate::effects::visible_key;
use crate::{InputKind, Modifiers};
use ferroshot_core::settings::recording::KeyFilter;

/// Text typed through AltGr, which Windows reports as Ctrl plus Alt, must not look like a
/// shortcut: it would show and store characters of a password. `ctrl_alt_types` says whether the
/// layout produces a character for Ctrl+Alt and this key.
pub(super) fn shortcut_modifiers(
    mut modifiers: Modifiers,
    alt_gr: bool,
    ctrl_alt_types: bool,
) -> Modifiers {
    if alt_gr || (modifiers.ctrl && modifiers.alt && ctrl_alt_types) {
        modifiers.ctrl = false;
        modifiers.alt = false;
    }
    modifiers
}

/// Remembers the presses that passed the filter. Only those get a release, with the label and
/// modifiers of the press, and every one of them gets it.
#[derive(Default)]
pub(super) struct KeyGate {
    held: Vec<(u16, String, Modifiers)>,
}

impl KeyGate {
    pub(super) fn press(
        &mut self,
        code: u16,
        filter: KeyFilter,
        label: String,
        modifiers: Modifiers,
    ) -> Option<InputKind> {
        let kind = key(label.clone(), modifiers, true);
        if !visible_key(filter, &kind) {
            return None;
        }
        if self.held.iter().all(|(held, ..)| *held != code) {
            self.held.push((code, label, modifiers));
        }
        Some(kind)
    }

    pub(super) fn release(&mut self, code: u16) -> Option<InputKind> {
        let index = self.held.iter().position(|(held, ..)| *held == code)?;
        let (_, label, modifiers) = self.held.remove(index);
        Some(key(label, modifiers, false))
    }

    /// Releases every held key for which `lost` is true, for when its release will not arrive or
    /// must not be waited for.
    pub(super) fn release_where(&mut self, lost: impl Fn(u16) -> bool) -> Vec<InputKind> {
        let codes: Vec<u16> = self.held.iter().map(|(code, ..)| *code).collect();
        codes
            .into_iter()
            .filter(|&code| lost(code))
            .filter_map(|code| self.release(code))
            .collect()
    }
}

fn key(label: String, modifiers: Modifiers, pressed: bool) -> InputKind {
    InputKind::Key {
        label,
        modifiers,
        pressed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL_ALT: Modifiers = Modifiers {
        ctrl: true,
        alt: true,
        shift: false,
        meta: false,
    };

    fn press(gate: &mut KeyGate, code: u16, label: &str, modifiers: Modifiers) -> bool {
        gate.press(code, KeyFilter::ShortcutsOnly, label.into(), modifiers)
            .is_some()
    }

    #[test]
    fn alt_gr_text_is_not_a_shortcut() {
        for (alt_gr, types) in [(true, false), (false, true)] {
            let modifiers = shortcut_modifiers(CTRL_ALT, alt_gr, types);
            assert!(!press(&mut KeyGate::default(), 1, "Q", modifiers));
        }
        let shortcut = shortcut_modifiers(CTRL_ALT, false, false);
        assert!(press(&mut KeyGate::default(), 1, "T", shortcut));
    }

    #[test]
    fn a_filtered_press_gets_no_release() {
        let mut gate = KeyGate::default();
        assert!(!press(&mut gate, 1, "A", Modifiers::default()));
        assert_eq!(gate.release(1), None);
    }

    #[test]
    fn a_forwarded_press_is_released_with_its_own_modifiers() {
        let mut gate = KeyGate::default();
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        assert!(press(&mut gate, 1, "C", ctrl));
        assert!(press(&mut gate, 1, "C", ctrl));
        assert_eq!(gate.release(1), Some(key("C".into(), ctrl, false)));
        assert_eq!(gate.release(1), None);
    }

    #[test]
    fn lost_keys_are_all_released_once() {
        let mut gate = KeyGate::default();
        press(&mut gate, 1, "Enter", Modifiers::default());
        press(&mut gate, 2, "Escape", Modifiers::default());
        assert_eq!(gate.release_where(|code| code == 2).len(), 1);
        assert_eq!(gate.release_where(|_| true).len(), 1);
        assert!(gate.release_where(|_| true).is_empty());
    }
}
