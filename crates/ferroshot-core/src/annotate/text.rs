//! Text layout and glyph rasterization with the embedded DejaVu Sans font.

use super::Point2;
use ab_glyph::{Font, FontRef, Glyph, PxScale, ScaleFont, point};
use std::sync::LazyLock;

static FONT: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!(
        "../../../../third_party/dejavu/DejaVuSans.ttf"
    ))
    .expect("embedded DejaVu Sans is a valid font")
});

pub struct Layout {
    pub glyphs: Vec<Glyph>,
    pub width: f32,
    pub height: f32,
}

/// Lays `text` out with its top-left corner at `origin`; `\n` starts a new line.
pub fn layout(text: &str, size: f32, origin: Point2) -> Layout {
    let scale = PxScale::from(size.max(1.0));
    let scaled = FONT.as_scaled(scale);
    let line_height = scaled.height() + scaled.line_gap();
    let mut glyphs = Vec::new();
    let mut width = 0.0_f32;
    let mut lines = 0;
    for (index, line) in text.lines().enumerate() {
        let baseline = origin.y + scaled.ascent() + index as f32 * line_height;
        width = width.max(layout_line(
            line,
            scale,
            point(origin.x, baseline),
            &mut glyphs,
        ));
        lines = index + 1;
    }
    Layout {
        glyphs,
        width,
        height: scaled.height() + lines.saturating_sub(1) as f32 * line_height,
    }
}

fn layout_line(line: &str, scale: PxScale, start: ab_glyph::Point, out: &mut Vec<Glyph>) -> f32 {
    let scaled = FONT.as_scaled(scale);
    let mut caret = start.x;
    let mut previous = None;
    for ch in line.chars() {
        let mut glyph = scaled.scaled_glyph(ch);
        if let Some(prev) = previous {
            caret += scaled.kern(prev, glyph.id);
        }
        previous = Some(glyph.id);
        glyph.position = point(caret, start.y);
        caret += scaled.h_advance(glyph.id);
        out.push(glyph);
    }
    caret - start.x
}

/// Size of the laid-out text box.
pub fn measure(text: &str, size: f32) -> (f32, f32) {
    let laid = layout(text, size, Point2::default());
    (laid.width, laid.height)
}

/// Calls `plot(x, y, coverage)` for every covered pixel of `layout`.
pub fn rasterize(layout: &Layout, mut plot: impl FnMut(i32, i32, f32)) {
    for glyph in &layout.glyphs {
        let Some(outlined) = FONT.outline_glyph(glyph.clone()) else {
            continue;
        };
        let bounds = outlined.px_bounds();
        let (left, top) = (bounds.min.x as i32, bounds.min.y as i32);
        outlined.draw(|x, y, coverage| plot(left + x as i32, top + y as i32, coverage));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wider_text_and_more_lines_measure_larger() {
        let (w1, h1) = measure("ab", 20.0);
        let (w2, _) = measure("abcd", 20.0);
        let (_, h2) = measure("ab\ncd", 20.0);
        assert!(w2 > w1 && h2 > h1 * 1.5);
    }

    #[test]
    fn rasterize_covers_pixels_inside_the_measured_box() {
        let laid = layout("Hi", 24.0, Point2 { x: 10.0, y: 10.0 });
        let mut covered = 0;
        rasterize(&laid, |x, y, c| {
            if c > 0.5 {
                covered += 1;
                assert!(x >= 9 && (x as f32) <= 10.0 + laid.width + 1.0);
                assert!(y >= 9 && (y as f32) <= 10.0 + laid.height + 1.0);
            }
        });
        assert!(covered > 20);
    }
}
