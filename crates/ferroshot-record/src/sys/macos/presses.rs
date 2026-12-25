//! What of a key press may leave the tap. Pure code.

use crate::{InputKind, Modifiers};

/// On macOS Option composes text ("@", the euro sign). Reporting it as Alt would make such
/// characters look like shortcuts, so it only counts together with Ctrl or Command, or on a key that
/// types no text.
pub fn shortcut_modifiers(held: Modifiers, types_text: bool) -> Modifiers {
    Modifiers {
        alt: held.alt && (held.ctrl || held.meta || !types_text),
        ..held
    }
}

/// The presses that were passed on. A release is only passed on for one of them, as the press
/// reported it, because the modifiers held at release time say nothing about what may be shown.
#[derive(Default)]
pub struct Presses {
    held: Vec<(u16, String, Modifiers)>,
}

impl Presses {
    /// Returns the event to forward for a press that passed the filter, or for one that did not.
    pub fn press(
        &mut self,
        code: u16,
        label: String,
        modifiers: Modifiers,
        allowed: bool,
    ) -> Option<InputKind> {
        if !allowed {
            return None;
        }
        if !self.held.iter().any(|(held, ..)| *held == code) {
            self.held.push((code, label.clone(), modifiers));
        }
        Some(InputKind::Key {
            label,
            modifiers,
            pressed: true,
        })
    }

    pub fn release(&mut self, code: u16) -> Option<InputKind> {
        let index = self.held.iter().position(|(held, ..)| *held == code)?;
        let (_, label, modifiers) = self.held.remove(index);
        Some(release_of(label, modifiers))
    }

    /// Releases for everything still held: on pause, when keys get hidden, when the tap may have
    /// missed events and at the end.
    pub fn release_all(&mut self) -> Vec<InputKind> {
        self.held
            .drain(..)
            .map(|(_, label, modifiers)| release_of(label, modifiers))
            .collect()
    }
}

fn release_of(label: String, modifiers: Modifiers) -> InputKind {
    InputKind::Key {
        label,
        modifiers,
        pressed: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTION: Modifiers = Modifiers {
        ctrl: false,
        alt: true,
        shift: false,
        meta: false,
    };

    #[test]
    fn option_that_composes_text_is_not_alt() {
        assert!(!shortcut_modifiers(OPTION, true).alt);
        assert!(shortcut_modifiers(OPTION, false).alt);
        let with_command = Modifiers {
            meta: true,
            ..OPTION
        };
        assert!(shortcut_modifiers(with_command, true).alt);
    }

    #[test]
    fn only_forwarded_presses_are_released_and_as_they_were_pressed() {
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        let mut presses = Presses::default();
        assert!(presses.press(8, "C".into(), ctrl, true).is_some());
        assert!(
            presses
                .press(9, "V".into(), Modifiers::default(), false)
                .is_none()
        );
        assert_eq!(presses.release(9), None);
        assert_eq!(presses.release(8), Some(release_of("C".into(), ctrl)));
        assert_eq!(presses.release(8), None);
    }

    #[test]
    fn release_all_empties_what_is_held() {
        let mut presses = Presses::default();
        presses.press(1, "A".into(), Modifiers::default(), true);
        presses.press(1, "A".into(), Modifiers::default(), true);
        assert_eq!(presses.release_all().len(), 1);
        assert!(presses.release_all().is_empty());
    }
}
