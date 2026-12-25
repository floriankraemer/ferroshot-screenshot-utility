use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};

/// Straight-alpha colour as an anti-aliased paint.
pub fn paint(rgb: [u8; 3], alpha: f32) -> Paint<'static> {
    let [r, g, b] = rgb;
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(
        r,
        g,
        b,
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    ));
    paint.anti_alias = true;
    paint
}

pub fn fill(target: &mut Pixmap, path: &Path, paint: &Paint) {
    target.fill_path(path, paint, FillRule::Winding, Transform::identity(), None);
}

pub fn stroke(target: &mut Pixmap, path: &Path, paint: &Paint, width: f32) {
    let stroke = Stroke {
        width,
        ..Stroke::default()
    };
    target.stroke_path(path, paint, &stroke, Transform::identity(), None);
}

/// `None` for a rectangle without area.
pub fn rounded_rect(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
    let rect = Rect::from_xywh(x, y, w, h)?;
    let (l, t, r, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let k = radius.min(w / 2.0).min(h / 2.0);
    let mut path = PathBuilder::new();
    path.move_to(l + k, t);
    path.line_to(r - k, t);
    path.quad_to(r, t, r, t + k);
    path.line_to(r, b - k);
    path.quad_to(r, b, r - k, b);
    path.line_to(l + k, b);
    path.quad_to(l, b, l, b - k);
    path.line_to(l, t + k);
    path.quad_to(l, t, l + k, t);
    path.close();
    path.finish()
}

/// A copy with every premultiplied channel scaled, which makes it that much more transparent.
pub fn faded(source: &Pixmap, factor: f32) -> Pixmap {
    let mut copy = source.clone();
    let factor = factor.clamp(0.0, 1.0);
    for byte in copy.data_mut() {
        *byte = (f32::from(*byte) * factor).round() as u8;
    }
    copy
}
