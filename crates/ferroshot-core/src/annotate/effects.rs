//! Pixel effects on premultiplied RGBA8 buffers: blur and pixelate of a region.

use crate::geometry::Rect;

pub const BLUR_RADIUS: usize = 6;
pub const PIXELATE_BLOCK: u32 = 10;
const BLUR_PASSES: usize = 3;

type Px = [f32; 4];

/// Pixelates `region` (clipped to the buffer) into square blocks anchored at the region origin.
pub fn pixelate(data: &mut [u8], width: u32, height: u32, region: &Rect, block: u32) {
    let Some(area) = clip(region, width, height) else {
        return;
    };
    let block = block.max(1);
    for by in (0..area.h).step_by(block as usize) {
        for bx in (0..area.w).step_by(block as usize) {
            let cell = Rect::new(
                area.x + bx as i32,
                area.y + by as i32,
                block.min(area.w - bx),
                block.min(area.h - by),
            );
            average_fill(data, width, &cell);
        }
    }
}

/// Gaussian-like blur (three box passes) of `region`, sampling only inside the region.
pub fn blur(data: &mut [u8], width: u32, height: u32, region: &Rect, radius: usize) {
    let Some(area) = clip(region, width, height) else {
        return;
    };
    let (w, h) = (area.w as usize, area.h as usize);
    let mut pixels = gather(data, width, &area);
    for _ in 0..BLUR_PASSES {
        for row in pixels.chunks_mut(w) {
            blur_line(row, radius);
        }
        blur_columns(&mut pixels, w, h, radius);
    }
    scatter(data, width, &area, &pixels);
}

fn clip(region: &Rect, width: u32, height: u32) -> Option<Rect> {
    region.intersect(&Rect::new(0, 0, width, height))
}

fn offset(width: u32, x: i32, y: i32) -> usize {
    (y as usize * width as usize + x as usize) * 4
}

fn average_fill(data: &mut [u8], width: u32, cell: &Rect) {
    let mut sum = [0u32; 4];
    for_each_pixel(width, cell, |at| {
        (0..4).for_each(|c| sum[c] += u32::from(data[at + c]));
    });
    let count = cell.w * cell.h;
    let mean: [u8; 4] = std::array::from_fn(|c| ((sum[c] + count / 2) / count) as u8);
    for_each_pixel(width, cell, |at| data[at..at + 4].copy_from_slice(&mean));
}

fn for_each_pixel(width: u32, cell: &Rect, mut visit: impl FnMut(usize)) {
    for y in cell.y..cell.y + cell.h as i32 {
        for x in cell.x..cell.x + cell.w as i32 {
            visit(offset(width, x, y));
        }
    }
}

fn gather(data: &[u8], width: u32, area: &Rect) -> Vec<Px> {
    let mut out = Vec::with_capacity((area.w * area.h) as usize);
    for_each_pixel(width, area, |at| {
        out.push(std::array::from_fn(|c| f32::from(data[at + c])));
    });
    out
}

fn scatter(data: &mut [u8], width: u32, area: &Rect, pixels: &[Px]) {
    let mut next = pixels.iter();
    for_each_pixel(width, area, |at| {
        if let Some(px) = next.next() {
            (0..4).for_each(|c| data[at + c] = px[c].round() as u8);
        }
    });
}

fn blur_columns(pixels: &mut [Px], w: usize, h: usize, radius: usize) {
    let mut column = vec![[0.0; 4]; h];
    for x in 0..w {
        for (y, slot) in column.iter_mut().enumerate() {
            *slot = pixels[y * w + x];
        }
        blur_line(&mut column, radius);
        for (y, px) in column.iter().enumerate() {
            pixels[y * w + x] = *px;
        }
    }
}

fn blur_line(line: &mut [Px], radius: usize) {
    let n = line.len();
    let mut prefix: Vec<Px> = Vec::with_capacity(n + 1);
    prefix.push([0.0; 4]);
    for px in line.iter() {
        let last = prefix[prefix.len() - 1];
        prefix.push(std::array::from_fn(|c| last[c] + px[c]));
    }
    for (i, out) in line.iter_mut().enumerate() {
        let (lo, hi) = (i.saturating_sub(radius), (i + radius).min(n - 1));
        let count = (hi - lo + 1) as f32;
        *out = std::array::from_fn(|c| (prefix[hi + 1][c] - prefix[lo][c]) / count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkerboard(size: u32) -> Vec<u8> {
        let mut data = Vec::new();
        for y in 0..size {
            for x in 0..size {
                let v = 255 * ((x + y) % 2) as u8;
                data.extend_from_slice(&[v, v, v, 255]);
            }
        }
        data
    }

    fn variance(data: &[u8]) -> f64 {
        let values: Vec<f64> = data.chunks(4).map(|p| f64::from(p[0])).collect();
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64
    }

    #[test]
    fn blur_reduces_variance_inside_the_region_only() {
        let mut data = checkerboard(32);
        let original = data.clone();
        blur(&mut data, 32, 32, &Rect::new(8, 8, 16, 16), 3);
        let inner = |d: &[u8]| -> Vec<u8> {
            (8..24)
                .flat_map(|y| d[offset(32, 8, y)..offset(32, 24, y)].to_vec())
                .collect()
        };
        assert!(variance(&inner(&data)) < variance(&inner(&original)) / 4.0);
        assert_eq!(data[..offset(32, 0, 8)], original[..offset(32, 0, 8)]);
    }

    #[test]
    fn pixelate_makes_uniform_blocks() {
        let mut data = checkerboard(16);
        pixelate(&mut data, 16, 16, &Rect::new(0, 0, 16, 16), 4);
        for y in 0..16 {
            for x in 0..16 {
                let (bx, by) = (x / 4 * 4, y / 4 * 4);
                let a = offset(16, x, y);
                let b = offset(16, bx, by);
                assert_eq!(data[a..a + 4], data[b..b + 4]);
            }
        }
    }

    #[test]
    fn regions_outside_the_buffer_are_ignored() {
        let mut data = checkerboard(8);
        let original = data.clone();
        blur(&mut data, 8, 8, &Rect::new(20, 20, 5, 5), 3);
        pixelate(&mut data, 8, 8, &Rect::new(-9, -9, 5, 5), 3);
        assert_eq!(data, original);
    }

    #[test]
    fn partial_region_is_clipped_not_rejected() {
        let mut data = checkerboard(8);
        pixelate(&mut data, 8, 8, &Rect::new(-4, -4, 8, 8), 4);
        assert_eq!(data[0..4], data[offset(8, 3, 3)..offset(8, 3, 3) + 4]);
    }
}
