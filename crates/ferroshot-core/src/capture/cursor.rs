use super::Capture;
use crate::geometry::Point;
use image::{RgbaImage, imageops};

/// Mouse cursor bitmap with straight (non-premultiplied) alpha.
#[derive(Clone, Debug)]
pub struct CursorImage {
    pub image: RgbaImage,
    /// Top-left corner in virtual desktop pixels, the hotspot already subtracted.
    pub origin: Point,
}

impl CursorImage {
    /// `pixels` are row-major `0xAARRGGBB` with premultiplied alpha, as X11 XFixes delivers them.
    pub fn from_premultiplied_argb(
        pixels: &[u32],
        width: u32,
        height: u32,
        origin: Point,
    ) -> Option<Self> {
        let bytes: Vec<u8> = pixels.iter().flat_map(|&p| unpremultiply(p)).collect();
        RgbaImage::from_raw(width, height, bytes).map(|image| Self { image, origin })
    }
}

fn unpremultiply(argb: u32) -> [u8; 4] {
    let alpha = (argb >> 24) & 0xff;
    let channel = |shift: u32| -> u8 {
        let value = (argb >> shift) & 0xff;
        if alpha == 0 {
            return 0;
        }
        ((value * 255 + alpha / 2) / alpha).min(255) as u8
    };
    [channel(16), channel(8), channel(0), alpha as u8]
}

/// Blends `cursor` into `shot`; the part outside the captured area is clipped.
pub fn draw(shot: &mut Capture, cursor: &CursorImage) {
    imageops::overlay(
        &mut shot.image,
        &cursor.image,
        i64::from(cursor.origin.x) - i64::from(shot.origin.x),
        i64::from(cursor.origin.y) - i64::from(shot.origin.y),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;
    use image::Rgba;

    fn blank(origin: Rect) -> Capture {
        Capture {
            image: RgbaImage::from_pixel(origin.w, origin.h, Rgba([0, 0, 0, 255])),
            origin,
            monitors: Vec::new(),
            title: None,
        }
    }

    #[test]
    fn premultiplied_colors_are_restored() {
        let half_red = 0x80_80_00_00;
        let cursor =
            CursorImage::from_premultiplied_argb(&[half_red, 0], 2, 1, Point::default()).unwrap();
        assert_eq!(*cursor.image.get_pixel(0, 0), Rgba([255, 0, 0, 128]));
        assert_eq!(*cursor.image.get_pixel(1, 0), Rgba([0, 0, 0, 0]));
    }

    #[test]
    fn wrong_pixel_count_is_rejected() {
        assert!(CursorImage::from_premultiplied_argb(&[0], 2, 2, Point::default()).is_none());
    }

    #[test]
    fn cursor_is_placed_relative_to_the_capture_and_clipped() {
        let white = RgbaImage::from_pixel(2, 2, Rgba([255, 255, 255, 255]));
        let cursor = CursorImage {
            image: white,
            origin: Point { x: 99, y: 49 },
        };
        let mut shot = blank(Rect::new(100, 50, 4, 4));
        draw(&mut shot, &cursor);
        assert_eq!(*shot.image.get_pixel(0, 0), Rgba([255, 255, 255, 255]));
        assert_eq!(*shot.image.get_pixel(1, 1), Rgba([0, 0, 0, 255]));
    }

    #[test]
    fn translucent_cursor_blends_with_the_screen() {
        let ghost = RgbaImage::from_pixel(1, 1, Rgba([255, 255, 255, 128]));
        let cursor = CursorImage {
            image: ghost,
            origin: Point { x: 0, y: 0 },
        };
        let mut shot = blank(Rect::new(0, 0, 1, 1));
        draw(&mut shot, &cursor);
        let blended = shot.image.get_pixel(0, 0).0[0];
        assert!((120..=136).contains(&blended), "{blended}");
    }
}
