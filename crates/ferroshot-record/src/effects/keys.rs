//! Which key combinations are on screen, where, and how faded.

use super::filter::visible_key;
use super::keycaps;
use super::paint::faded;
use super::sprite::Sprite;
use crate::{InputKind, Modifiers};
use ferroshot_core::geometry::Size;
use ferroshot_core::settings::recording::{Anchor, KeyOverlay};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tiny_skia::Pixmap;

const FADE_STEPS: usize = 8;
const FADE_STEP: Duration = Duration::from_millis(30);
const MAX_CHIPS: usize = 5;
const MAX_LABEL_CHARS: usize = 24;

#[cfg(target_os = "macos")]
const META: &str = "Cmd";
#[cfg(windows)]
const META: &str = "Win";
#[cfg(not(any(windows, target_os = "macos")))]
const META: &str = "Super";

#[derive(Debug)]
struct Chip {
    parts: Vec<String>,
    label: String,
    at: Duration,
    held: bool,
    /// Index 0 is fully visible; the rest are the fade-out steps, made when first shown.
    images: [Option<Arc<Pixmap>>; FADE_STEPS],
}

impl Chip {
    fn image(&mut self, step: usize) -> Option<Arc<Pixmap>> {
        if self.images[step].is_none() {
            let alpha = 1.0 - step as f32 / FADE_STEPS as f32;
            let full = self.images[0].as_deref()?;
            self.images[step] = Some(Arc::new(faded(full, alpha)));
        }
        self.images[step].clone()
    }

    /// A lone modifier that is still held and now part of a larger combination.
    fn is_prefix_of(&self, parts: &[String]) -> bool {
        self.held
            && self
                .parts
                .iter()
                .all(|p| is_modifier(p) && parts.contains(p))
            && self.parts.len() < parts.len()
    }
}

#[derive(Debug)]
pub struct KeyFx {
    settings: KeyOverlay,
    frame: Size,
    scale: f32,
    visible: bool,
    chips: VecDeque<Chip>,
}

impl KeyFx {
    pub fn new(settings: KeyOverlay, frame: Size, scale: f32) -> Self {
        Self {
            settings,
            frame,
            scale,
            visible: true,
            chips: VecDeque::new(),
        }
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        if !visible {
            self.chips.clear();
        }
    }

    pub fn key(&mut self, kind: &InputKind, at: Duration) {
        let InputKind::Key {
            label,
            modifiers,
            pressed,
        } = kind
        else {
            return;
        };
        let label: String = label.chars().take(MAX_LABEL_CHARS).collect();
        if !pressed {
            self.release(&label);
            return;
        }
        if self.settings.show && self.visible && visible_key(self.settings.filter, kind) {
            self.press(label, *modifiers, at);
        }
    }

    fn release(&mut self, label: &str) {
        for chip in self.chips.iter_mut().filter(|c| c.label == label) {
            chip.held = false;
        }
    }

    fn press(&mut self, label: String, modifiers: Modifiers, at: Duration) {
        let parts = parts(&label, modifiers);
        if let Some(last) = self.chips.back_mut() {
            // Auto-repeat keeps the chip alive instead of adding one per repetition.
            if last.held && last.parts == parts {
                last.at = at;
                return;
            }
        }
        if self.chips.back().is_some_and(|c| c.is_prefix_of(&parts)) {
            self.chips.pop_back();
        }
        let height = self.settings.size as f32 * self.scale;
        let Some(image) = keycaps::draw(&parts, &self.settings, height) else {
            return;
        };
        if self.chips.len() == MAX_CHIPS {
            self.chips.pop_front();
        }
        let mut images: [Option<Arc<Pixmap>>; FADE_STEPS] = Default::default();
        images[0] = Some(Arc::new(image));
        self.chips.push_back(Chip {
            parts,
            label,
            at,
            held: true,
            images,
        });
    }

    pub fn sprites(&mut self, at: Duration, out: &mut Vec<Sprite>) {
        let display = Duration::from_millis(self.settings.display_ms.into());
        self.chips
            .retain(|c| fade_step(at.saturating_sub(c.at), display) < FADE_STEPS);
        let images: Vec<Arc<Pixmap>> = self
            .chips
            .iter_mut()
            .filter_map(|c| c.image(fade_step(at.saturating_sub(c.at), display)))
            .collect();
        self.place(images, out);
    }

    /// One row, newest on the right; the oldest are left out when the row does not fit.
    fn place(&self, mut images: Vec<Arc<Pixmap>>, out: &mut Vec<Sprite>) {
        let margin = (self.settings.margin as f32 * self.scale).round() as i64;
        let gap = (self.settings.size as f32 * self.scale * 0.3).round() as i64;
        let (frame_w, frame_h) = (i64::from(self.frame.w), i64::from(self.frame.h));
        let width_of = |row: &[Arc<Pixmap>]| {
            let widths: i64 = row.iter().map(|i| i64::from(i.width())).sum();
            widths + gap * (row.len() as i64 - 1).max(0)
        };
        while images.len() > 1 && width_of(&images) > frame_w - 2 * margin {
            images.remove(0);
        }
        let total = width_of(&images);
        let anchor = self.settings.anchor;
        let mut x = match anchor {
            Anchor::TopLeft | Anchor::BottomLeft => margin,
            Anchor::TopCentre | Anchor::BottomCentre => (frame_w - total) / 2,
            Anchor::TopRight | Anchor::BottomRight => frame_w - margin - total,
        };
        let top = matches!(
            anchor,
            Anchor::TopLeft | Anchor::TopCentre | Anchor::TopRight
        );
        for image in images {
            let y = if top {
                margin
            } else {
                frame_h - margin - i64::from(image.height())
            };
            let width = i64::from(image.width());
            out.push(Sprite {
                x: x as i32,
                y: y as i32,
                image,
            });
            x += width + gap;
        }
    }
}

/// 0 while fully visible, [`FADE_STEPS`] or more once gone.
fn fade_step(age: Duration, display: Duration) -> usize {
    match age.checked_sub(display) {
        None => 0,
        Some(over) => (over.as_millis() / FADE_STEP.as_millis()) as usize + 1,
    }
}

fn is_modifier(part: &str) -> bool {
    ["Ctrl", "Alt", "Shift", META].contains(&part)
}

/// Modifier names followed by the key; a modifier key itself is not listed twice.
fn parts(label: &str, modifiers: Modifiers) -> Vec<String> {
    let mut parts: Vec<String> = [
        (modifiers.ctrl, "Ctrl"),
        (modifiers.alt, "Alt"),
        (modifiers.shift, "Shift"),
        (modifiers.meta, META),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, name)| name.to_string())
    .collect();
    if !parts.iter().any(|p| p == label) {
        parts.push(label.to_string());
    }
    parts
}
