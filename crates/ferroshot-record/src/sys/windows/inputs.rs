//! What the user does while recording: turned into video coordinates and passed to the effects,
//! the click sound and, in layer mode, the project file.

use super::audio::AudioThread;
use super::compose::Placement;
use super::hooks::{self, Hooks, Raw, RawEvent};
use super::keygate::KeyGate;
use super::keys;
use super::pointer;
use super::shared::Shared;
use crate::effects::{Renderer, Sprite};
use crate::project::{Entry, Header, Writer};
use crate::{InputEvent, InputKind, RecordingRequest, Result};
use ferroshot_core::geometry::{Point, Rect};
use ferroshot_core::settings::recording::{EffectsMode, KeyFilter};
use std::path::PathBuf;
use std::time::Duration;

/// From virtual desktop pixels to video frame pixels.
#[derive(Clone, Copy)]
pub(super) struct Mapping {
    /// Top-left corner of the recorded area on the desktop.
    pub origin: (i32, i32),
    pub placement: Placement,
}

impl Mapping {
    fn frame(self, at: (i32, i32)) -> Point {
        let map = |value: i32, origin: i32, offset: f32| {
            ((value - origin) as f32 * self.placement.zoom + offset).round() as i32
        };
        Point {
            x: map(at.0, self.origin.0, self.placement.x),
            y: map(at.1, self.origin.1, self.placement.y),
        }
    }
}

struct Layer {
    writer: Writer,
    path: PathBuf,
    /// `None` when the pointer is not wanted in the result.
    pointer: Option<pointer::Shape>,
}

pub(super) struct Inputs {
    hooks: Option<Hooks>,
    /// Burned-in mode draws while recording.
    renderer: Option<Renderer>,
    layer: Option<Layer>,
    click_sound: bool,
    filter: KeyFilter,
    keys: KeyGate,
    mapping: Mapping,
    /// Where the effects were last told that the pointer is, in the frame.
    pointer: Option<Point>,
}

impl Inputs {
    pub(super) fn open(
        request: &RecordingRequest,
        header: Header,
        mapping: Mapping,
    ) -> Result<Self> {
        let settings = &request.settings;
        let (cursor, keys) = (&settings.cursor, &settings.keys);
        let separate = settings.effects_mode == EffectsMode::SeparateLayer;
        let watched = separate
            || cursor.highlight
            || cursor.click_animation
            || cursor.click_sound
            || keys.show;
        let hooks = watched.then(|| Hooks::install(keys.show)).transpose()?;
        let layer = separate
            .then(|| Layer::create(request, header))
            .transpose()?;
        let renderer = (!separate).then(|| {
            let frame = Rect::new(0, 0, header.width, header.height);
            Renderer::new(*cursor, *keys, frame, header.scale)
        });
        Ok(Self {
            hooks,
            renderer,
            layer,
            click_sound: cursor.click_sound,
            filter: keys.filter,
            keys: KeyGate::default(),
            mapping,
            pointer: None,
        })
    }

    /// Handles what has happened since the last call, and follows a moved or resized window.
    pub(super) fn drain(
        &mut self,
        shared: &Shared,
        mapping: Mapping,
        audio: Option<&AudioThread>,
    ) -> Result<()> {
        self.mapping = mapping;
        let visible = shared.keys_visible();
        let pending: Vec<RawEvent> = self
            .hooks
            .as_ref()
            .map_or_else(Vec::new, |hooks| hooks.events.try_iter().collect());
        for raw in pending {
            self.handle(shared, raw, visible, audio)?;
        }
        self.locate(shared)?;
        // Keys whose release will not arrive (secure desktop, unplugged keyboard) or that must
        // not stay up (pause, hidden key display).
        let hide = !visible || shared.clock().is_paused();
        self.release_keys(shared, |code| hide || !hooks::is_down(code))?;
        if let Some(renderer) = &mut self.renderer {
            renderer.set_keys_visible(visible);
        }
        Ok(())
    }

    /// Releases every key that is still shown; for the end of the recording.
    pub(super) fn release_all(&mut self, shared: &Shared) -> Result<()> {
        self.release_keys(shared, |_| true)
    }

    fn release_keys(&mut self, shared: &Shared, lost: impl Fn(u16) -> bool) -> Result<()> {
        let released = self.keys.release_where(lost);
        if released.is_empty() {
            return Ok(());
        }
        let at = shared.clock().length();
        for kind in released {
            self.deliver(&InputEvent { at, kind }, None)?;
        }
        Ok(())
    }

    fn handle(
        &mut self,
        shared: &Shared,
        raw: RawEvent,
        keys_visible: bool,
        audio: Option<&AudioThread>,
    ) -> Result<()> {
        let (position, length) = {
            let clock = shared.clock();
            (clock.position(raw.stamp), clock.length())
        };
        // Events from a pause have no place in the recording, except that a key goes up.
        let release = matches!(raw.kind, Raw::Key { pressed: false, .. });
        let Some(at) = position.or(release.then_some(length)) else {
            return Ok(());
        };
        match self.translate(raw.kind, keys_visible) {
            Some(kind) => self.deliver(&InputEvent { at, kind }, audio),
            None => Ok(()),
        }
    }

    /// Tells the effects where the pointer is. Asked for instead of taken from the mouse hook,
    /// which does not see a pointer that a program moves.
    pub(super) fn locate(&mut self, shared: &Shared) -> Result<()> {
        if self.hooks.is_none() {
            return Ok(());
        }
        let Some(at) = pointer::position() else {
            return Ok(());
        };
        let at = self.mapping.frame(at);
        if self.pointer.replace(at) == Some(at) {
            return Ok(());
        }
        let event = InputEvent {
            at: shared.clock().length(),
            kind: InputKind::PointerMoved(at),
        };
        self.deliver(&event, None)
    }

    /// Stores a changed pointer shape in layer mode.
    pub(super) fn watch_pointer(&mut self, at: Duration) -> Result<()> {
        let Some(layer) = &mut self.layer else {
            return Ok(());
        };
        let Some(image) = layer.pointer.as_mut().and_then(pointer::Shape::changed) else {
            return Ok(());
        };
        layer.writer.write(&Entry::Pointer { at, image })
    }

    pub(super) fn sprites(&mut self, at: Duration) -> Vec<Sprite> {
        self.renderer
            .as_mut()
            .map_or_else(Vec::new, |renderer| renderer.sprites(at))
    }

    /// Closes the project file and returns its path.
    pub(super) fn finish(self) -> Result<Option<PathBuf>> {
        let Some(layer) = self.layer else {
            return Ok(None);
        };
        layer.writer.finish()?;
        Ok(Some(layer.path))
    }

    fn translate(&mut self, raw: Raw, keys_visible: bool) -> Option<InputKind> {
        match raw {
            Raw::Button {
                button,
                pressed,
                at,
            } => Some(InputKind::Button {
                button,
                pressed,
                at: self.mapping.frame(at),
            }),
            Raw::Key {
                code,
                pressed: false,
                ..
            } => self.keys.release(code),
            Raw::Key {
                code,
                scan,
                modifiers,
                alt_gr,
                ..
            } => {
                if !keys_visible {
                    return None;
                }
                let (label, modifiers) = keys::label(code, scan, modifiers, alt_gr)?;
                // Nothing filtered out goes anywhere, least of all into a file.
                self.keys.press(code, self.filter, label, modifiers)
            }
        }
    }

    fn deliver(&mut self, event: &InputEvent, audio: Option<&AudioThread>) -> Result<()> {
        let clicked = matches!(event.kind, InputKind::Button { pressed: true, .. });
        if let (true, true, Some(audio)) = (clicked, self.click_sound, audio) {
            audio.click(event.at);
        }
        if let Some(renderer) = &mut self.renderer {
            renderer.handle(event);
        }
        match &mut self.layer {
            Some(layer) => layer.writer.write(&Entry::Input(event.clone())),
            None => Ok(()),
        }
    }
}

impl Layer {
    fn create(request: &RecordingRequest, header: Header) -> Result<Self> {
        let path = crate::project::path_for(&request.output);
        Ok(Self {
            writer: Writer::create(&path, &header)?,
            path,
            pointer: request.include_pointer.then(pointer::Shape::default),
        })
    }
}
