//! Writes video frames with the effects on top, for live recording and for export.

use super::compositor::Compositor;
use super::writer::Writer;
use crate::Result;
use crate::effects::{Renderer, Sprite};
use objc2_core_video::CVPixelBuffer;
use std::sync::Arc;
use std::time::Duration;

/// An unchanged screen is still written this often, so the audio tracks are never held back.
const KEEPALIVE: Duration = Duration::from_millis(500);

#[derive(Debug, PartialEq, Eq)]
pub enum Emitted {
    Written,
    /// Nothing new to show.
    Unchanged,
    /// The encoder was not ready or had no free buffer.
    Busy,
}

pub struct Painter {
    /// `None` for a clean video (layer mode).
    pub renderer: Option<Renderer>,
    compositor: Compositor,
    shown: Vec<Sprite>,
    last: Option<Duration>,
}

impl Painter {
    pub fn new(renderer: Option<Renderer>) -> Self {
        Self {
            renderer,
            compositor: Compositor::new(),
            shown: Vec::new(),
            last: None,
        }
    }

    pub fn last(&self) -> Option<Duration> {
        self.last
    }

    /// Writes the frame shown at `at`. `changed` says that `source` is new or must be written again.
    pub fn emit(
        &mut self,
        writer: &mut Writer,
        source: &CVPixelBuffer,
        at: Duration,
        changed: bool,
    ) -> Result<Emitted> {
        let sprites = self
            .renderer
            .as_mut()
            .map(|r| r.sprites(at))
            .unwrap_or_default();
        let stale = self
            .last
            .is_none_or(|last| at.saturating_sub(last) >= KEEPALIVE);
        // The first frame starts the video, whenever the screen delivered it.
        let at = if self.last.is_none() {
            Duration::ZERO
        } else {
            at
        };
        let early = self.last.is_some_and(|last| at <= last);
        if early || (!changed && !stale && same(&sprites, &self.shown)) {
            return Ok(Emitted::Unchanged);
        }
        if !writer.video_ready() {
            return Ok(Emitted::Busy);
        }
        if sprites.is_empty() {
            writer.append_video(source, at)?;
        } else {
            let Some(out) = writer.pool_buffer() else {
                return Ok(Emitted::Busy);
            };
            self.compositor.compose(source, &sprites, &out);
            writer.append_video(&out, at)?;
        }
        self.shown = sprites;
        self.last = Some(at);
        Ok(Emitted::Written)
    }
}

fn same(a: &[Sprite], b: &[Sprite]) -> bool {
    let equal =
        |a: &Sprite, b: &Sprite| a.x == b.x && a.y == b.y && Arc::ptr_eq(&a.image, &b.image);
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(a, b))
}
