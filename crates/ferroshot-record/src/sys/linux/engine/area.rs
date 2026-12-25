//! Which part of a captured frame is recorded.

use crate::{Point, RecordError, Rect, Result};

/// Pixels cut off each side of a captured frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crop {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

/// Position and size of a monitor in the compositor's logical desktop coordinates.
pub type Logical = (Point, (u32, u32));

/// The part of a `width` x `height` frame to keep, with even sides as H.264 requires, and the
/// monitor scale.
pub fn crop(
    (width, height): (u32, u32),
    logical: Option<Logical>,
    region: Option<Rect>,
) -> Result<(Crop, f32)> {
    let (position, (logical_width, _)) = logical.unwrap_or((Point::default(), (width, height)));
    let scale = width as f32 / logical_width.max(1) as f32;
    let whole = Rect::new(0, 0, width, height);
    // The region is in desktop pixels, the monitor position in logical units.
    let wanted = region.map_or(whole, |r| {
        let x = r.x - (position.x as f32 * scale).round() as i32;
        let y = r.y - (position.y as f32 * scale).round() as i32;
        Rect::new(x, y, r.w, r.h)
    });
    let left = wanted.x.clamp(0, width as i32) as u32;
    let top = wanted.y.clamp(0, height as i32) as u32;
    let right = (i64::from(wanted.x) + i64::from(wanted.w)).clamp(0, i64::from(width)) as u32;
    let bottom = (i64::from(wanted.y) + i64::from(wanted.h)).clamp(0, i64::from(height)) as u32;
    let kept_width = right.saturating_sub(left) & !1;
    let kept_height = bottom.saturating_sub(top) & !1;
    if kept_width == 0 || kept_height == 0 {
        return Err(RecordError::Unsupported(
            "the region is outside the screen that was picked".into(),
        ));
    }
    let crop = Crop {
        left,
        top,
        right: width - left - kept_width,
        bottom: height - top - kept_height,
    };
    Ok((crop, scale))
}

/// What places a Wayland stream on the desktop.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mapping {
    pub logical: Option<Logical>,
    pub region: Option<Rect>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_is_cropped_from_its_monitor_with_even_sides() {
        let monitor = Some((Point { x: 1920, y: 0 }, (1920, 1080)));
        let region = Some(Rect::new(3940, 10, 101, 51));
        let (crop, scale) = crop((3840, 2160), monitor, region).unwrap();
        assert_eq!(scale, 2.0);
        assert_eq!(
            crop,
            Crop {
                left: 100,
                top: 10,
                right: 3640,
                bottom: 2100
            }
        );
    }

    #[test]
    fn odd_frames_lose_a_pixel_and_outside_regions_fail() {
        let (even, _) = crop((801, 601), None, None).unwrap();
        assert_eq!((even.right, even.bottom), (1, 1));
        assert!(crop((800, 600), None, Some(Rect::new(900, 0, 10, 10))).is_err());
    }
}
