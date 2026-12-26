//! The system pointer, drawn by the export of layer-mode recordings.

use super::sprite::Sprite;
use crate::{Point, PointerImage};
use std::sync::Arc;
use tiny_skia::{ColorU8, Pixmap};

const CACHE: usize = 16;

#[derive(Debug, Default)]
pub struct PointerFx {
    current: Option<(Point, Arc<Pixmap>)>,
    /// Pointers alternate between few shapes; keeping them preserves the `Arc` identity.
    cache: Vec<(Arc<PointerImage>, Arc<Pixmap>)>,
}

impl PointerFx {
    /// An image whose buffer does not match its size is treated as a hidden pointer; project files
    /// are validated when read.
    pub fn set(&mut self, image: Option<Arc<PointerImage>>) {
        self.current = image.and_then(|image| {
            let pixmap = self.pixmap(&image)?;
            Some((image.hotspot, pixmap))
        });
    }

    fn pixmap(&mut self, image: &Arc<PointerImage>) -> Option<Arc<Pixmap>> {
        let known = self.cache.iter().find(|(known, _)| known == image);
        if let Some((_, pixmap)) = known {
            return Some(pixmap.clone());
        }
        let pixmap = Arc::new(premultiplied(image)?);
        if self.cache.len() == CACHE {
            self.cache.remove(0);
        }
        self.cache.push((image.clone(), pixmap.clone()));
        Some(pixmap)
    }

    pub fn sprite(&self, at: Point) -> Option<Sprite> {
        let (hotspot, image) = self.current.as_ref()?;
        Some(Sprite {
            x: at.x.saturating_sub(hotspot.x),
            y: at.y.saturating_sub(hotspot.y),
            image: image.clone(),
        })
    }
}

fn premultiplied(image: &PointerImage) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(image.width, image.height)?;
    if image.rgba.len() != pixmap.data().len() {
        return None;
    }
    let (source, _) = image.rgba.as_chunks::<4>();
    for (target, &[r, g, b, a]) in pixmap.pixels_mut().iter_mut().zip(source) {
        *target = ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    Some(pixmap)
}
