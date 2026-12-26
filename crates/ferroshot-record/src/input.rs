//! What the user did while recording. Positions are video frame pixels: (0, 0) is the top-left
//! corner of the recorded area, and points outside the frame are allowed.

use ferroshot_core::geometry::Point;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Windows, Command or Super key.
    pub meta: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputKind {
    PointerMoved(Point),
    Button {
        button: MouseButton,
        pressed: bool,
        at: Point,
    },
    Key {
        /// Text for the keycap without the modifiers, such as `A`, `Enter` or `F5`.
        label: String,
        modifiers: Modifiers,
        pressed: bool,
    },
}

/// Hides the key label, so that no log or panic message can hold typed text.
impl fmt::Debug for InputKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PointerMoved(at) => write!(f, "PointerMoved({at:?})"),
            Self::Button {
                button,
                pressed,
                at,
            } => write!(f, "Button({button:?}, pressed: {pressed}, {at:?})"),
            Self::Key { pressed, .. } => write!(f, "Key(<hidden>, pressed: {pressed})"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputEvent {
    /// Time since the start of the recording, pauses excluded.
    pub at: Duration,
    pub kind: InputKind,
}

/// The system mouse pointer, needed by layer mode, which records without it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerImage {
    pub width: u32,
    pub height: u32,
    /// Offset of the click point from the top-left corner of the image.
    pub hotspot: Point,
    /// Row-major RGBA with straight alpha, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_never_holds_the_key_label() {
        let key = InputKind::Key {
            label: "Secret".into(),
            modifiers: Modifiers::default(),
            pressed: true,
        };
        assert!(!format!("{key:?}").contains("Secret"));
    }
}
