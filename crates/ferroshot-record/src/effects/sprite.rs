use std::sync::Arc;
use tiny_skia::Pixmap;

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

/// Whether two frames have the same overlays.
pub fn unchanged(a: &[Sprite], b: &[Sprite]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| (a.x, a.y) == (b.x, b.y) && Arc::ptr_eq(&a.image, &b.image))
}
