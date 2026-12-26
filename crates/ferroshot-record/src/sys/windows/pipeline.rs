//! Canvas, colour conversion and encoder: the part that recording and export share.

use super::compose::Compositor;
use super::convert::{Converter, Direction};
use super::d3d::Gpu;
use super::encoder::{Config, Encoder};
use super::stats::{Stage, Stats};
use crate::Result;
use crate::effects::Sprite;
use crate::mp4::Packet;
use std::time::Duration;

pub(super) struct Pipeline {
    pub compositor: Compositor,
    converter: Converter,
    pub encoder: Encoder,
    pub stats: Stats,
}

impl Pipeline {
    pub(super) fn new(gpu: &Gpu, config: Config) -> Result<Self> {
        let encoder = Encoder::new(gpu, config)?;
        Ok(Self {
            compositor: Compositor::new(gpu, config.width, config.height)?,
            converter: Converter::new(gpu, config.width, config.height, Direction::BgraToNv12)?,
            encoder,
            stats: Stats::default(),
        })
    }

    /// Encodes the current source with `sprites` on top. `false` means the encoder was busy and the
    /// frame was not taken.
    pub(super) fn emit(
        &mut self,
        sprites: &[Sprite],
        pts: Duration,
        packets: &mut Vec<Packet>,
    ) -> Result<bool> {
        let Some(input) = self.encoder.acquire(packets)? else {
            return Ok(false);
        };
        let (compositor, converter) = (&mut self.compositor, &self.converter);
        self.stats.time(Stage::Draw, || compositor.draw(sprites))?;
        self.stats.time(Stage::Convert, || {
            converter.convert((&compositor.canvas, 0), (&input.texture, input.slice))
        })?;
        let encoder = &mut self.encoder;
        self.stats
            .time(Stage::Encode, || encoder.submit(input, pts, packets))?;
        Ok(true)
    }
}
