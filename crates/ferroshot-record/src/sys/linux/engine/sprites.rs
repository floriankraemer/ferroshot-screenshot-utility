//! Turns effect sprites into a GStreamer overlay composition, which `gloverlaycompositor` blends on
//! the GPU and `VideoOverlayComposition::blend` on the CPU.

use crate::effects::{Pixmap, Sprite};
use gstreamer as gst;
use gstreamer_video as gst_video;
use std::collections::HashMap;
use std::sync::Arc;

struct Cached {
    /// Keeps the address, which is the cache key, from being reused.
    _image: Arc<Pixmap>,
    pixels: gst::Buffer,
    placed: Option<((i32, i32), gst_video::VideoOverlayRectangle)>,
}

#[derive(Default)]
pub struct Compositor {
    cache: HashMap<usize, Cached>,
}

/// The overlay format of GStreamer is BGRA on little-endian machines.
fn pixel_buffer(image: &Pixmap) -> Option<gst::Buffer> {
    let mut data = image.data().to_vec();
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let mut buffer = gst::Buffer::from_mut_slice(data);
    gst_video::VideoMeta::add(
        buffer.get_mut()?,
        gst_video::VideoFrameFlags::empty(),
        gst_video::VideoFormat::Bgra,
        image.width(),
        image.height(),
    )
    .ok()?;
    Some(buffer)
}

impl Cached {
    fn new(sprite: &Sprite) -> Option<Self> {
        Some(Self {
            _image: sprite.image.clone(),
            pixels: pixel_buffer(&sprite.image)?,
            placed: None,
        })
    }

    fn rectangle(&mut self, sprite: &Sprite) -> gst_video::VideoOverlayRectangle {
        let at = (sprite.x, sprite.y);
        if let Some((placed, rectangle)) = &self.placed
            && *placed == at
        {
            return rectangle.clone();
        }
        let rectangle = gst_video::VideoOverlayRectangle::new_raw(
            &self.pixels,
            sprite.x,
            sprite.y,
            sprite.image.width(),
            sprite.image.height(),
            gst_video::VideoOverlayFormatFlags::PREMULTIPLIED_ALPHA,
        );
        self.placed = Some((at, rectangle.clone()));
        rectangle
    }
}

impl Compositor {
    pub fn compose(&mut self, sprites: &[Sprite]) -> Option<gst_video::VideoOverlayComposition> {
        let mut previous = std::mem::take(&mut self.cache);
        let mut rectangles = Vec::with_capacity(sprites.len());
        for sprite in sprites {
            let key = Arc::as_ptr(&sprite.image) as usize;
            let cached = previous.remove(&key).or_else(|| self.cache.remove(&key));
            let Some(mut cached) = cached.or_else(|| Cached::new(sprite)) else {
                continue;
            };
            rectangles.push(cached.rectangle(sprite));
            self.cache.insert(key, cached);
        }
        if rectangles.is_empty() {
            return None;
        }
        gst_video::VideoOverlayComposition::new(rectangles.iter()).ok()
    }
}
