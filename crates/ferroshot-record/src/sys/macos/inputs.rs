//! Feeds the tapped events to the effects or, in layer mode, into the project file.

use super::presses::Presses;
use super::shared::Shared;
use super::tap::{Raw, RawKind, Tap};
use super::{pointer, target};
use crate::effects::{Renderer, visible_key};
use crate::project::{self, Entry};
use crate::{InputEvent, InputKind, Point, PointerImage, Result};
use ferroshot_core::settings::recording::KeyFilter;
use objc2_core_foundation::CGPoint;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::Duration;

/// Where the captured area lies, to turn global points into video pixels.
pub struct Area {
    pub origin: CGPoint,
    pub scale: f64,
    pub window: Option<u32>,
}

impl Area {
    fn pixel(&self, at: CGPoint) -> Point {
        Point {
            x: ((at.x - self.origin.x) * self.scale).round() as i32,
            y: ((at.y - self.origin.y) * self.scale).round() as i32,
        }
    }
}

/// The project file of layer mode.
pub struct Log {
    pub writer: project::Writer,
    /// Record the system pointer image too.
    pub pointer: bool,
    pub shape: Option<Arc<PointerImage>>,
}

pub struct Inputs {
    pub events: Receiver<Raw>,
    pub tap: Option<Tap>,
    pub area: Area,
    pub filter: KeyFilter,
    pub log: Option<Log>,
    pub presses: Presses,
    /// Latest recording time handled, where forced releases are placed.
    pub seen: Duration,
}

impl Inputs {
    /// Takes everything that arrived since the last call. `position` is `None` while paused.
    pub fn drain(
        &mut self,
        shared: &Shared,
        mut renderer: Option<&mut Renderer>,
        position: Option<Duration>,
    ) -> Result<()> {
        let visible = shared.keys_visible.load(Ordering::Relaxed);
        while let Ok(raw) = self.events.try_recv() {
            let Some(at) = shared.timeline().position(raw.stamp) else {
                continue;
            };
            self.seen = self.seen.max(at);
            if matches!(raw.kind, RawKind::Button(_, true, _)) {
                shared.mixer().click(at);
            }
            for kind in self.convert(raw.kind, visible) {
                self.deliver(InputEvent { at, kind }, renderer.as_deref_mut())?;
            }
        }
        self.seen = self.seen.max(position.unwrap_or_default());
        if shared.release_due.swap(false, Ordering::Relaxed) {
            self.release_keys(renderer.as_deref_mut())?;
        }
        if let Some(renderer) = renderer {
            renderer.set_keys_visible(visible);
        }
        Ok(())
    }

    pub fn release_keys(&mut self, mut renderer: Option<&mut Renderer>) -> Result<()> {
        for kind in self.presses.release_all() {
            let at = self.seen;
            self.deliver(InputEvent { at, kind }, renderer.as_deref_mut())?;
        }
        Ok(())
    }

    fn convert(&mut self, raw: RawKind, visible: bool) -> Vec<InputKind> {
        match raw {
            RawKind::Moved(at) => vec![InputKind::PointerMoved(self.area.pixel(at))],
            RawKind::Button(button, pressed, at) => vec![InputKind::Button {
                button,
                pressed,
                at: self.area.pixel(at),
            }],
            RawKind::KeyDown(code, label, modifiers) => {
                let press = InputKind::Key {
                    label: label.clone(),
                    modifiers,
                    pressed: true,
                };
                let allowed = visible && visible_key(self.filter, &press);
                let forwarded = self.presses.press(code, label, modifiers, allowed);
                forwarded.into_iter().collect()
            }
            RawKind::KeyUp(code) => self.presses.release(code).into_iter().collect(),
            RawKind::Lost => self.presses.release_all(),
        }
    }

    fn deliver(&mut self, event: InputEvent, renderer: Option<&mut Renderer>) -> Result<()> {
        if let Some(renderer) = renderer {
            renderer.handle(&event);
        }
        if let Some(log) = &mut self.log {
            log.writer.write(&Entry::Input(event))?;
        }
        Ok(())
    }

    /// The slower checks: a window that moved, a pointer that changed its shape.
    pub fn poll(&mut self, at: Duration) -> Result<()> {
        if let Some(origin) = self.area.window.and_then(target::window_origin) {
            self.area.origin = origin;
        }
        let scale = self.area.scale;
        let Some(log) = self.log.as_mut().filter(|log| log.pointer) else {
            return Ok(());
        };
        let shape = pointer::current(scale).map(Arc::new);
        if shape == log.shape {
            return Ok(());
        }
        log.shape.clone_from(&shape);
        log.writer.write(&Entry::Pointer { at, image: shape })
    }
}
