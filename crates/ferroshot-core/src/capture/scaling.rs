use crate::geometry::Rect;

/// Largest factor of all monitors, never below 1. Platforms that report logical points use it to
/// express the whole desktop in one physical pixel grid.
pub fn desktop_factor(scales: &[f32]) -> f32 {
    scales.iter().copied().fold(1.0, f32::max)
}

pub fn scale_rect(rect: Rect, factor: f32) -> Rect {
    let scale = |v: i64| (v as f64 * f64::from(factor)).round();
    Rect::new(
        scale(i64::from(rect.x)) as i32,
        scale(i64::from(rect.y)) as i32,
        scale(i64::from(rect.w)) as u32,
        scale(i64::from(rect.h)) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factor_is_the_largest_scale_and_at_least_one() {
        assert_eq!(desktop_factor(&[1.0, 2.0, 1.5]), 2.0);
        assert_eq!(desktop_factor(&[0.5]), 1.0);
        assert_eq!(desktop_factor(&[]), 1.0);
    }

    #[test]
    fn scaling_keeps_negative_origins() {
        assert_eq!(
            scale_rect(Rect::new(-1440, 10, 1440, 900), 2.0),
            Rect::new(-2880, 20, 2880, 1800)
        );
    }

    #[test]
    fn fractional_scales_round_to_whole_pixels() {
        assert_eq!(
            scale_rect(Rect::new(0, 0, 101, 51), 1.5),
            Rect::new(0, 0, 152, 77)
        );
    }
}
