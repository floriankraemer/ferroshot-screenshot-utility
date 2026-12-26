//! Keycap labels of macOS virtual key codes.

use objc2_core_graphics::{CGEvent, CGEventFlags};

/// Keys that type no character, or one that is not readable on a keycap.
const NAMED: [(u16, &str); 27] = [
    (36, "Enter"),
    (48, "Tab"),
    (49, "Space"),
    (51, "Backspace"),
    (53, "Escape"),
    (76, "Enter"),
    (96, "F5"),
    (97, "F6"),
    (98, "F7"),
    (99, "F3"),
    (100, "F8"),
    (101, "F9"),
    (103, "F11"),
    (109, "F10"),
    (111, "F12"),
    (115, "Home"),
    (116, "Page Up"),
    (117, "Delete"),
    (118, "F4"),
    (119, "End"),
    (120, "F2"),
    (121, "Page Down"),
    (122, "F1"),
    (123, "Left"),
    (124, "Right"),
    (125, "Down"),
    (126, "Up"),
];

/// Whether the key produces a character, which Option can change.
pub fn types_text(code: u16) -> bool {
    let space = 49;
    code == space || !NAMED.iter().any(|(named, _)| *named == code)
}

/// `None` for keys without a printable label.
pub fn label(code: u16, event: &CGEvent) -> Option<String> {
    if let Some((_, name)) = NAMED.iter().find(|(named, _)| *named == code) {
        return Some((*name).into());
    }
    // A fresh event without modifiers, so Ctrl+C reads "C" and not a control character. The
    // tapped event is the fallback.
    let plain = CGEvent::new_keyboard_event(None, code, true);
    CGEvent::set_flags(plain.as_deref(), CGEventFlags(0));
    plain.as_deref().and_then(typed).or_else(|| typed(event))
}

fn typed(event: &CGEvent) -> Option<String> {
    let mut units = [0_u16; 8];
    let mut length = 0;
    // SAFETY: the buffer holds the eight units announced as its size.
    unsafe {
        CGEvent::keyboard_get_unicode_string(
            Some(event),
            units.len() as _,
            &mut length,
            units.as_mut_ptr(),
        );
    }
    let text = String::from_utf16_lossy(units.get(..length as usize)?);
    let printable = !text.is_empty() && !text.chars().any(|c| c.is_control() || c.is_whitespace());
    printable.then(|| text.to_uppercase())
}
