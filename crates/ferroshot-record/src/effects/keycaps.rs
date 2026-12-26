//! Rasterizes one key combination as a row of keycaps.

use super::paint::{faded, fill, paint, rounded_rect, stroke};
use ferroshot_core::annotate::{Point2, layout, rasterize};
use ferroshot_core::settings::recording::{KeyOverlay, KeyStyle};
use tiny_skia::Pixmap;

struct Palette {
    fill: ([u8; 3], f32),
    border: [u8; 3],
    text: [u8; 3],
}

fn palette(style: KeyStyle) -> Palette {
    match style {
        KeyStyle::Dark => Palette {
            fill: ([32, 32, 36], 1.0),
            border: [110, 110, 118],
            text: [255, 255, 255],
        },
        KeyStyle::Light => Palette {
            fill: ([244, 244, 246], 1.0),
            border: [150, 150, 158],
            text: [24, 24, 28],
        },
        // A faint backing keeps the white outline readable on bright content.
        KeyStyle::Outline => Palette {
            fill: ([0, 0, 0], 0.35),
            border: [255, 255, 255],
            text: [255, 255, 255],
        },
    }
}

/// One keycap per part, joined by `+`. `height` is the keycap height in frame pixels.
pub fn draw(parts: &[String], settings: &KeyOverlay, height: f32) -> Option<Pixmap> {
    let palette = palette(settings.style);
    let font = height * 0.48;
    let gap = height * 0.12;
    let plus = text_width("+", font) + 2.0 * gap;
    let widths: Vec<f32> = parts
        .iter()
        .map(|part| (text_width(part, font) + height * 0.55).max(height).ceil())
        .collect();
    let total = widths.iter().sum::<f32>() + plus * parts.len().saturating_sub(1) as f32;
    let mut pixmap = Pixmap::new(total.ceil() as u32, height.ceil() as u32)?;
    let mut x = 0.0;
    for (index, (part, width)) in parts.iter().zip(widths).enumerate() {
        if index > 0 {
            text_centred(&mut pixmap, "+", font, (x, plus), palette.text);
            x += plus;
        }
        cap(&mut pixmap, &palette, x, width, height);
        text_centred(&mut pixmap, part, font, (x, width), palette.text);
        x += width;
    }
    Some(faded(&pixmap, settings.opacity as f32 / 100.0))
}

fn cap(pixmap: &mut Pixmap, palette: &Palette, x: f32, width: f32, height: f32) {
    let line = (height * 0.05).max(1.0);
    let inset = line / 2.0;
    let Some(path) = rounded_rect(x + inset, inset, width - line, height - line, height * 0.18)
    else {
        return;
    };
    fill(pixmap, &path, &paint(palette.fill.0, palette.fill.1));
    stroke(pixmap, &path, &paint(palette.border, 1.0), line);
}

fn text_width(text: &str, size: f32) -> f32 {
    layout(text, size, Point2::default()).width
}

/// Centres `text` in the column that starts at `column.0` and is `column.1` wide.
fn text_centred(pixmap: &mut Pixmap, text: &str, size: f32, column: (f32, f32), rgb: [u8; 3]) {
    let measured = layout(text, size, Point2::default());
    let origin = Point2 {
        x: column.0 + (column.1 - measured.width) / 2.0,
        y: (pixmap.height() as f32 - measured.height) / 2.0,
    };
    let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);
    let data = pixmap.data_mut();
    rasterize(&layout(text, size, origin), |x, y, coverage| {
        if x < 0 || y < 0 || x >= w || y >= h {
            return;
        }
        let start = (y * w + x) as usize * 4;
        blend(&mut data[start..start + 4], rgb, coverage.min(1.0));
    });
}

/// "Source over" of an opaque colour with `coverage` onto a premultiplied pixel.
fn blend(pixel: &mut [u8], [r, g, b]: [u8; 3], coverage: f32) {
    for (channel, source) in pixel.iter_mut().zip([r, g, b, 255]) {
        let mixed = f32::from(source) * coverage + f32::from(*channel) * (1.0 - coverage);
        *channel = mixed.round() as u8;
    }
}
