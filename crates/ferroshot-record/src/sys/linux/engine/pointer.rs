//! Pointer images as the display servers deliver them.

use crate::{Point, PointerImage};
use std::sync::Arc;

/// `pixels` are premultiplied ARGB words.
pub fn from_premultiplied(
    width: u32,
    height: u32,
    hotspot: Point,
    pixels: impl Iterator<Item = u32>,
) -> Arc<PointerImage> {
    let rgba = pixels
        .flat_map(|pixel| {
            let [a, r, g, b] = pixel.to_be_bytes();
            let straight = |channel: u8| {
                (u32::from(channel) * 255)
                    .checked_div(u32::from(a))
                    .unwrap_or(0)
                    .min(255) as u8
            };
            [straight(r), straight(g), straight(b), a]
        })
        .collect();
    Arc::new(PointerImage {
        width,
        height,
        hotspot,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_is_divided_out() {
        let image = from_premultiplied(2, 1, Point::default(), [0x8040_0000, 0].into_iter());
        assert_eq!(image.rgba, [127, 0, 0, 128, 0, 0, 0, 0]);
    }
}
