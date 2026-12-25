//! Turns input events and style settings into sprites. Pure code, no OS calls. Every backend and
//! the export draw effects with this module only, so they look the same everywhere.

use crate::{InputEvent, InputKind, PointerImage, Rect};
use ferroshot_core::settings::recording::{CursorEffects, KeyFilter, KeyOverlay};
use std::sync::Arc;
use std::time::Duration;

pub use tiny_skia::Pixmap;

/// One overlay to blend over the video frame, "source over" with premultiplied alpha.
#[derive(Clone, Debug)]
pub struct Sprite {
    /// Top-left corner in frame pixels; the sprite may reach outside the frame.
    pub x: i32,
    pub y: i32,
    /// Premultiplied RGBA. Unchanged content keeps the same `Arc`, so a backend can cache one GPU
    /// texture per [`Arc::ptr_eq`] identity while it holds a clone of the `Arc`.
    pub image: Arc<Pixmap>,
}

/// Effect state of one recording: pointer position, running click ripples and visible keys.
/// Honouring the `show`, `highlight` and `click_animation` switches is this type's job.
#[derive(Debug)]
pub struct Renderer {}

impl Renderer {
    /// `frame` is the video size (its `x` and `y` are ignored); `scale` is the monitor scale factor
    /// by which the pixel sizes of the settings are multiplied.
    pub fn new(_cursor: CursorEffects, _keys: KeyOverlay, _frame: Rect, _scale: f32) -> Self {
        Self {}
    }

    /// Takes events in time order. Key events are filtered again here with [`visible_key`].
    pub fn handle(&mut self, _event: &InputEvent) {}

    /// Layer-mode export only: draws the system pointer, which the video does not contain.
    pub fn set_pointer_image(&mut self, _image: Option<Arc<PointerImage>>) {}

    /// The pause hotkey of the key display.
    pub fn set_keys_visible(&mut self, _visible: bool) {}

    /// Sprites of the frame shown at `at`, in paint order.
    pub fn sprites(&mut self, _at: Duration) -> Vec<Sprite> {
        Vec::new()
    }
}

/// Whether a key event may be shown or stored. Backends must call this before they write a key into
/// a layer-mode project file. Everything that is not a key is `false`.
pub fn visible_key(_filter: KeyFilter, _event: &InputKind) -> bool {
    false
}
