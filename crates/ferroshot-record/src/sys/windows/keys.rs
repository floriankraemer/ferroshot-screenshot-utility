//! Keycap text for a key, following the keyboard layout of the focused program.

use super::keygate::shortcut_modifiers;
use crate::Modifiers;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, ToUnicodeEx, VIRTUAL_KEY, VK_APPS, VK_BACK, VK_CAPITAL, VK_CONTROL,
    VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F24, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT,
    VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_NUMLOCK, VK_PAUSE, VK_PRIOR, VK_RCONTROL,
    VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SCROLL, VK_SHIFT, VK_SNAPSHOT, VK_SPACE,
    VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Asks `ToUnicodeEx` to leave the keyboard state alone, so dead keys keep working.
const KEEP_STATE: u32 = 4;

const NAMED: [(VIRTUAL_KEY, &str); 20] = [
    (VK_ESCAPE, "Escape"),
    (VK_RETURN, "Enter"),
    (VK_TAB, "Tab"),
    (VK_BACK, "Backspace"),
    (VK_DELETE, "Delete"),
    (VK_INSERT, "Insert"),
    (VK_HOME, "Home"),
    (VK_END, "End"),
    (VK_PRIOR, "Page Up"),
    (VK_NEXT, "Page Down"),
    (VK_UP, "Up"),
    (VK_DOWN, "Down"),
    (VK_LEFT, "Left"),
    (VK_RIGHT, "Right"),
    (VK_SNAPSHOT, "Print Screen"),
    (VK_PAUSE, "Pause"),
    (VK_CAPITAL, "Caps Lock"),
    (VK_NUMLOCK, "Num Lock"),
    (VK_SCROLL, "Scroll Lock"),
    (VK_APPS, "Menu"),
];

/// Scan code of the left control key that Windows invents for AltGr.
const ALT_GR_CONTROL: u32 = 0x21d;

/// The label of a key and the modifiers including the key itself; `None` for keys without text and
/// for AltGr, which is a typing key and not a shortcut.
pub(super) fn label(
    code: u16,
    scan: u32,
    mut modifiers: Modifiers,
    alt_gr: bool,
) -> Option<(String, Modifiers)> {
    let key = VIRTUAL_KEY(code);
    if scan == ALT_GR_CONTROL || (key == VK_RMENU && modifiers.ctrl) {
        return None;
    }
    if let Some(name) = modifier(key, &mut modifiers) {
        return Some((name.into(), modifiers));
    }
    if (VK_F1.0..=VK_F24.0).contains(&code) {
        return Some((format!("F{}", code - VK_F1.0 + 1), modifiers));
    }
    if let Some((_, name)) = NAMED.iter().find(|(named, _)| *named == key) {
        return Some(((*name).into(), modifiers));
    }
    let name = if key == VK_SPACE {
        "Space".into()
    } else {
        typed(code, scan, &[])?
    };
    let ctrl_alt_types = typed(code, scan, &[VK_CONTROL, VK_MENU]).is_some();
    Some((name, shortcut_modifiers(modifiers, alt_gr, ctrl_alt_types)))
}

fn modifier(key: VIRTUAL_KEY, modifiers: &mut Modifiers) -> Option<&'static str> {
    let is = |keys: &[VIRTUAL_KEY]| keys.contains(&key);
    if is(&[VK_CONTROL, VK_LCONTROL, VK_RCONTROL]) {
        modifiers.ctrl = true;
        return Some("Ctrl");
    }
    if is(&[VK_MENU, VK_LMENU, VK_RMENU]) {
        modifiers.alt = true;
        return Some("Alt");
    }
    if is(&[VK_SHIFT, VK_LSHIFT, VK_RSHIFT]) {
        modifiers.shift = true;
        return Some("Shift");
    }
    if is(&[VK_LWIN, VK_RWIN]) {
        modifiers.meta = true;
        return Some("Win");
    }
    None
}

/// The character the layout produces with the keys in `held` down, upper case.
fn typed(code: u16, scan: u32, held: &[VIRTUAL_KEY]) -> Option<String> {
    let mut state = [0u8; 256];
    for key in held {
        state[usize::from(key.0)] = 0x80;
    }
    let mut text = [0u16; 8];
    // SAFETY: the buffers have the sizes the functions expect.
    let written = unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let layout = GetKeyboardLayout(thread);
        ToUnicodeEx(
            u32::from(code),
            scan,
            &state,
            &mut text,
            KEEP_STATE,
            Some(layout),
        )
    };
    // A negative result is a dead key, which left its accent in the buffer.
    let length = if written < 0 { 1 } else { written as usize };
    let label = String::from_utf16_lossy(&text[..length.min(text.len())]).to_uppercase();
    (!label.trim().is_empty() && !label.chars().any(char::is_control)).then_some(label)
}
