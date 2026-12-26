//! Turns input events and style settings into sprites. Pure code, no OS calls. Every backend and
//! the export draw effects with this module only, so they look the same everywhere.

mod cursor;
mod filter;
mod keycaps;
mod keys;
mod paint;
mod pointer;
mod sprite;
#[cfg(test)]
mod tests;

pub use filter::visible_key;
pub use sprite::{Sprite, unchanged};
pub use tiny_skia::Pixmap;

use crate::{InputEvent, InputKind, PointerImage, Rect};
use cursor::CursorFx;
use ferroshot_core::settings::recording::{CursorEffects, KeyOverlay};
use keys::KeyFx;
use pointer::PointerFx;
use std::sync::Arc;
use std::time::Duration;

/// Effect state of one recording: pointer position, running click ripples and visible keys.
/// Honouring the `show`, `highlight` and `click_animation` switches is this type's job.
#[derive(Debug)]
pub struct Renderer {
    cursor: CursorFx,
    keys: KeyFx,
    pointer: PointerFx,
}

impl Renderer {
    /// `frame` is the video size (its `x` and `y` are ignored); `scale` is the monitor scale factor
    /// by which the pixel sizes of the settings are multiplied.
    pub fn new(cursor: CursorEffects, keys: KeyOverlay, frame: Rect, scale: f32) -> Self {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale.clamp(0.25, 8.0)
        } else {
            1.0
        };
        Self {
            cursor: CursorFx::new(cursor, scale),
            keys: KeyFx::new(keys, frame.size(), scale),
            pointer: PointerFx::default(),
        }
    }

    /// Takes events in time order. Key events are filtered again here with [`visible_key`].
    pub fn handle(&mut self, event: &InputEvent) {
        match &event.kind {
            InputKind::PointerMoved(at) => self.cursor.move_to(*at),
            InputKind::Button { pressed, at, .. } => self.cursor.button(*at, *pressed, event.at),
            InputKind::Key { .. } => self.keys.key(&event.kind, event.at),
        }
    }

    /// Layer-mode export only: draws the system pointer, which the video does not contain.
    pub fn set_pointer_image(&mut self, image: Option<Arc<PointerImage>>) {
        self.pointer.set(image);
    }

    /// The pause hotkey of the key display.
    pub fn set_keys_visible(&mut self, visible: bool) {
        self.keys.set_visible(visible);
    }

    /// Sprites of the frame shown at `at`, in paint order.
    pub fn sprites(&mut self, at: Duration) -> Vec<Sprite> {
        let mut sprites = Vec::new();
        let position = self.cursor.position();
        self.cursor.sprites(at, &mut sprites);
        sprites.extend(position.and_then(|p| self.pointer.sprite(p)));
        self.keys.sprites(at, &mut sprites);
        sprites
    }
}
