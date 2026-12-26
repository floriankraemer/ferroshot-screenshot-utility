use super::{Entry, Header};
use crate::effects::{Renderer, Sprite};
use crate::{RecordingSettings, Rect};
use std::iter::Peekable;
use std::time::Duration;
use std::vec::IntoIter;

/// The recorded events in time order.
pub struct Entries(Peekable<IntoIter<Entry>>);

fn time(entry: &Entry) -> Duration {
    match entry {
        Entry::Input(event) => event.at,
        Entry::Pointer { at, .. } => *at,
    }
}

impl Entries {
    pub fn new(mut entries: Vec<Entry>) -> Self {
        // Input and pointer images come from different threads, so a file can be slightly unordered.
        entries.sort_by_key(time);
        Self(entries.into_iter().peekable())
    }

    /// Hands everything up to `until` to the renderer.
    pub fn feed(&mut self, renderer: &mut Renderer, until: Duration) {
        while let Some(entry) = self.0.next_if(|entry| time(entry) <= until) {
            match entry {
                Entry::Input(event) => renderer.handle(&event),
                Entry::Pointer { image, .. } => renderer.set_pointer_image(image),
            }
        }
    }
}

/// The effects over time, for an export.
pub struct Replay {
    renderer: Renderer,
    entries: Entries,
}

impl Replay {
    pub fn new(settings: &RecordingSettings, header: Header, entries: Vec<Entry>) -> Self {
        let frame = Rect::new(0, 0, header.width, header.height);
        Self {
            renderer: Renderer::new(settings.cursor, settings.keys, frame, header.scale),
            entries: Entries::new(entries),
        }
    }

    /// What to draw over the frame at `at`. Times must not decrease.
    pub fn sprites(&mut self, at: Duration) -> Vec<Sprite> {
        self.entries.feed(&mut self.renderer, at);
        self.renderer.sprites(at)
    }
}
