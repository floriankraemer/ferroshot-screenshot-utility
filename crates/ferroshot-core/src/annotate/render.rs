//! Rasterizes shapes onto an image with anti-aliasing.

use super::effects::{BLUR_RADIUS, PIXELATE_BLOCK, blur, pixelate};
use super::shapes::{MARKER_RADIUS, arrow_head_len};
use super::text::{layout, measure, rasterize};
use super::{Point2, Shape, Stroke};
use crate::geometry::Rect;
use image::{Rgba, RgbaImage};
use tiny_skia::{
    BlendMode, ColorU8, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap,
    Stroke as SkStroke, Transform,
};

const MIN_STROKE: f32 = 0.5;
const ARROW_HALF_ANGLE: f32 = 0.45;

pub fn render(shapes: &[Shape], base: &RgbaImage) -> RgbaImage {
    let Some(mut pixmap) = Pixmap::new(base.width(), base.height()) else {
        return base.clone();
    };
    load(&mut pixmap, base);
    shapes.iter().for_each(|shape| draw(&mut pixmap, shape));
    store(&pixmap)
}

fn load(pixmap: &mut Pixmap, base: &RgbaImage) {
    for (dst, src) in pixmap.pixels_mut().iter_mut().zip(base.pixels()) {
        let [r, g, b, a] = src.0;
        *dst = ColorU8::from_rgba(r, g, b, a).premultiply();
    }
}

fn store(pixmap: &Pixmap) -> RgbaImage {
    RgbaImage::from_fn(pixmap.width(), pixmap.height(), |x, y| {
        let px = pixmap.pixel(x, y).map(|p| p.demultiply());
        px.map_or(Rgba([0; 4]), |c| {
            Rgba([c.red(), c.green(), c.blue(), c.alpha()])
        })
    })
}

fn draw(pixmap: &mut Pixmap, shape: &Shape) {
    let (width, height) = (pixmap.width(), pixmap.height());
    match shape {
        Shape::Pen { points, stroke } => stroke_polyline(
            pixmap,
            points,
            stroke,
            LineCap::Round,
            BlendMode::SourceOver,
        ),
        Shape::Highlighter { points, stroke } => {
            stroke_polyline(pixmap, points, stroke, LineCap::Butt, BlendMode::Multiply)
        }
        Shape::Line { from, to, stroke } => stroke_polyline(
            pixmap,
            &[*from, *to],
            stroke,
            LineCap::Round,
            BlendMode::SourceOver,
        ),
        Shape::Arrow { from, to, stroke } => draw_arrow(pixmap, *from, *to, stroke),
        Shape::Rect { rect, stroke, fill } => draw_closed(pixmap, rect_path(rect), stroke, *fill),
        Shape::Ellipse { rect, stroke, fill } => {
            draw_closed(pixmap, ellipse_path(rect), stroke, *fill)
        }
        Shape::Text {
            pos,
            text,
            size,
            color,
        } => draw_text(pixmap, *pos, text, *size, *color),
        Shape::Marker { n, pos, color } => draw_marker(pixmap, *n, *pos, *color),
        Shape::Blur { rect } => blur(pixmap.data_mut(), width, height, rect, BLUR_RADIUS),
        Shape::Pixelate { rect } => {
            pixelate(pixmap.data_mut(), width, height, rect, PIXELATE_BLOCK)
        }
    }
}

fn paint(color: [u8; 4], blend: BlendMode) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
    paint.blend_mode = blend;
    paint.anti_alias = true;
    paint
}

fn sk_stroke(width: f32, cap: LineCap) -> SkStroke {
    SkStroke {
        width: width.max(MIN_STROKE),
        line_cap: cap,
        line_join: LineJoin::Round,
        ..SkStroke::default()
    }
}

fn polyline_path(points: &[Point2]) -> Option<Path> {
    let (first, rest) = points.split_first()?;
    let mut builder = PathBuilder::new();
    builder.move_to(first.x, first.y);
    if rest.is_empty() {
        builder.line_to(first.x + 0.01, first.y);
    }
    rest.iter().for_each(|p| builder.line_to(p.x, p.y));
    builder.finish()
}

fn stroke_polyline(
    pixmap: &mut Pixmap,
    points: &[Point2],
    stroke: &Stroke,
    cap: LineCap,
    blend: BlendMode,
) {
    let Some(path) = polyline_path(points) else {
        return;
    };
    let style = sk_stroke(stroke.width, cap);
    pixmap.stroke_path(
        &path,
        &paint(stroke.color, blend),
        &style,
        Transform::identity(),
        None,
    );
}

fn rect_path(rect: &Rect) -> Option<Path> {
    let bounds =
        tiny_skia::Rect::from_xywh(rect.x as f32, rect.y as f32, rect.w as f32, rect.h as f32)?;
    Some(PathBuilder::from_rect(bounds))
}

fn ellipse_path(rect: &Rect) -> Option<Path> {
    let bounds =
        tiny_skia::Rect::from_xywh(rect.x as f32, rect.y as f32, rect.w as f32, rect.h as f32)?;
    PathBuilder::from_oval(bounds)
}

fn draw_closed(pixmap: &mut Pixmap, path: Option<Path>, stroke: &Stroke, fill: Option<[u8; 4]>) {
    let Some(path) = path else {
        return;
    };
    if let Some(color) = fill {
        pixmap.fill_path(
            &path,
            &paint(color, BlendMode::SourceOver),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    let style = sk_stroke(stroke.width, LineCap::Butt);
    pixmap.stroke_path(
        &path,
        &paint(stroke.color, BlendMode::SourceOver),
        &style,
        Transform::identity(),
        None,
    );
}

fn draw_arrow(pixmap: &mut Pixmap, from: Point2, to: Point2, stroke: &Stroke) {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy);
    if length == 0.0 {
        return;
    }
    let head = arrow_head_len(stroke.width).min(length);
    let (ux, uy) = (dx / length, dy / length);
    let base = Point2 {
        x: to.x - ux * head * 0.8,
        y: to.y - uy * head * 0.8,
    };
    stroke_polyline(
        pixmap,
        &[from, base],
        stroke,
        LineCap::Butt,
        BlendMode::SourceOver,
    );
    fill_head(pixmap, to, (ux, uy), head, stroke.color);
}

fn fill_head(pixmap: &mut Pixmap, tip: Point2, dir: (f32, f32), head: f32, color: [u8; 4]) {
    let wing = |sign: f32| {
        let (sin, cos) = (sign * ARROW_HALF_ANGLE).sin_cos();
        let (rx, ry) = (-dir.0 * cos + dir.1 * sin, -dir.0 * sin - dir.1 * cos);
        (tip.x + rx * head, tip.y + ry * head)
    };
    let (a, b) = (wing(1.0), wing(-1.0));
    let mut builder = PathBuilder::new();
    builder.move_to(tip.x, tip.y);
    builder.line_to(a.0, a.1);
    builder.line_to(b.0, b.1);
    builder.close();
    if let Some(path) = builder.finish() {
        pixmap.fill_path(
            &path,
            &paint(color, BlendMode::SourceOver),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn draw_text(pixmap: &mut Pixmap, pos: Point2, text: &str, size: f32, color: [u8; 4]) {
    let laid = layout(text, size, pos);
    let (width, height) = (pixmap.width() as i32, pixmap.height() as i32);
    let data = pixmap.data_mut();
    rasterize(&laid, |x, y, coverage| {
        if x < 0 || y < 0 || x >= width || y >= height {
            return;
        }
        blend_pixel(
            &mut data[(y * width + x) as usize * 4..][..4],
            color,
            coverage,
        );
    });
}

fn blend_pixel(dst: &mut [u8], color: [u8; 4], coverage: f32) {
    let alpha = coverage.clamp(0.0, 1.0) * f32::from(color[3]) / 255.0;
    for c in 0..3 {
        let src = f32::from(color[c]) * alpha;
        dst[c] = (src + f32::from(dst[c]) * (1.0 - alpha)).round() as u8;
    }
    dst[3] = (alpha * 255.0 + f32::from(dst[3]) * (1.0 - alpha)).round() as u8;
}

fn draw_marker(pixmap: &mut Pixmap, n: u32, pos: Point2, color: [u8; 4]) {
    let Some(circle) = PathBuilder::from_circle(pos.x, pos.y, MARKER_RADIUS) else {
        return;
    };
    pixmap.fill_path(
        &circle,
        &paint(color, BlendMode::SourceOver),
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    let label = n.to_string();
    let size = MARKER_RADIUS * 1.2;
    let (w, h) = measure(&label, size);
    let origin = Point2 {
        x: pos.x - w / 2.0,
        y: pos.y - h / 2.0,
    };
    draw_text(pixmap, origin, &label, size, contrast(color));
}

fn contrast(background: [u8; 4]) -> [u8; 4] {
    let luma = 0.299 * f32::from(background[0])
        + 0.587 * f32::from(background[1])
        + 0.114 * f32::from(background[2]);
    if luma > 150.0 {
        [0, 0, 0, 255]
    } else {
        [255, 255, 255, 255]
    }
}
