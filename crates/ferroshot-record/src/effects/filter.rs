use crate::InputKind;
use ferroshot_core::settings::recording::KeyFilter;

/// Labels of keys that produce no text, lower case without separators.
const NON_TEXT: &[&str] = &[
    "escape",
    "esc",
    "enter",
    "return",
    "tab",
    "backspace",
    "delete",
    "del",
    "insert",
    "ins",
    "home",
    "end",
    "pageup",
    "pgup",
    "pagedown",
    "pgdn",
    "up",
    "down",
    "left",
    "right",
    "arrowup",
    "arrowdown",
    "arrowleft",
    "arrowright",
    "↑",
    "↓",
    "←",
    "→",
    "printscreen",
    "print",
    "prtsc",
    "pause",
    "capslock",
    "numlock",
    "scrolllock",
    "menu",
];

/// Whether a key event may be shown or stored. Backends must call this before they write a key into
/// a layer-mode project file. Everything that is not a key is `false`.
pub fn visible_key(filter: KeyFilter, event: &InputKind) -> bool {
    let InputKind::Key {
        label, modifiers, ..
    } = event
    else {
        return false;
    };
    filter == KeyFilter::All
        || modifiers.ctrl
        || modifiers.alt
        || modifiers.meta
        || is_non_text(label)
}

fn is_non_text(label: &str) -> bool {
    let name: String = label
        .chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect();
    NON_TEXT.contains(&name.as_str()) || is_function_key(&name)
}

fn is_function_key(name: &str) -> bool {
    name.strip_prefix('f')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n))
}
