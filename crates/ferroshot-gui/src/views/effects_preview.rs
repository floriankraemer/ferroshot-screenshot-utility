//! A looping sample of the recording effects, drawn by the same `Renderer` the recorder uses: the
//! pointer in the middle, a click and a key shortcut.

use crate::icons::{self, Icon};
use egui::{
    Color32, ColorImage, CornerRadius, Rect, Sense, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use ferroshot_core::geometry::{Point, Rect as PixelRect};
use ferroshot_core::settings::recording::{CursorEffects, KeyOverlay};
use ferroshot_record::effects::{Pixmap, Renderer, Sprite};
use ferroshot_record::{InputEvent, InputKind, Modifiers, MouseButton};
use std::sync::Arc;
use std::time::Duration;

const HEIGHT: f32 = 190.0;
const CYCLE: Duration = Duration::from_secs(2);
const FRAME: Duration = Duration::from_millis(50);
const POINTER_PT: f32 = 18.0;

/// What a running renderer was built from. A change of any of it starts over.
#[derive(Clone, Copy, PartialEq)]
struct Style {
    cursor: CursorEffects,
    keys: KeyOverlay,
    size: [u32; 2],
    scale: f32,
    cycle: u64,
}

struct Running {
    style: Style,
    renderer: Renderer,
    handled: usize,
}

#[derive(Default)]
pub struct EffectsPreview {
    running: Option<Running>,
    /// One texture per sprite image the last frame showed.
    textures: Vec<(Arc<Pixmap>, TextureHandle)>,
}

/// The sample input in time order, for a frame of `size` pixels.
fn sample_events(size: [u32; 2]) -> [InputEvent; 5] {
    let centre = Point {
        x: (size[0] / 2) as i32,
        y: (size[1] * 2 / 5) as i32,
    };
    let button = |pressed| InputKind::Button {
        button: MouseButton::Left,
        pressed,
        at: centre,
    };
    let key = |pressed| InputKind::Key {
        label: "S".into(),
        modifiers: Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
        pressed,
    };
    let at = |ms, kind| InputEvent {
        at: Duration::from_millis(ms),
        kind,
    };
    [
        at(0, InputKind::PointerMoved(centre)),
        at(400, button(true)),
        at(400, key(true)),
        at(550, button(false)),
        at(600, key(false)),
    ]
}

impl EffectsPreview {
    pub fn show(&mut self, ui: &mut Ui, cursor: CursorEffects, keys: KeyOverlay) {
        let width = ui.available_width();
        let (area, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
        if !ui.is_rect_visible(area) {
            return;
        }
        paint_backdrop(ui, area);
        let time = Duration::from_secs_f64(ui.input(|input| input.time).max(0.0));
        let scale = ui.ctx().pixels_per_point();
        let style = Style {
            cursor,
            keys,
            size: [(width * scale) as u32, (HEIGHT * scale) as u32],
            scale,
            cycle: (time.as_millis() / CYCLE.as_millis()) as u64,
        };
        let at = Duration::from_millis((time.as_millis() % CYCLE.as_millis()) as u64);
        let sprites = self.sprites(style, at);
        self.paint(ui, area, scale, &sprites);
        paint_pointer(ui, area, style);
        ui.ctx().request_repaint_after(FRAME);
    }

    fn sprites(&mut self, style: Style, at: Duration) -> Vec<Sprite> {
        let running = match self.running.take() {
            Some(running) if running.style == style => running,
            _ => Running::new(style),
        };
        let running = self.running.insert(running);
        for event in sample_events(style.size).iter().skip(running.handled) {
            if event.at > at {
                break;
            }
            running.renderer.handle(event);
            running.handled += 1;
        }
        running.renderer.sprites(at)
    }

    fn paint(&mut self, ui: &Ui, area: Rect, scale: f32, sprites: &[Sprite]) {
        let painter = ui.painter().with_clip_rect(area);
        let mut kept = Vec::with_capacity(sprites.len());
        for sprite in sprites {
            let texture = self.texture(ui, &sprite.image);
            let size = vec2(sprite.image.width() as f32, sprite.image.height() as f32) / scale;
            let corner = area.min + vec2(sprite.x as f32, sprite.y as f32) / scale;
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            let at = Rect::from_min_size(corner, size);
            painter.image(texture.id(), at, uv, Color32::WHITE);
            kept.push((sprite.image.clone(), texture));
        }
        self.textures = kept;
    }

    fn texture(&self, ui: &Ui, image: &Arc<Pixmap>) -> TextureHandle {
        let known = self
            .textures
            .iter()
            .find(|(kept, _)| Arc::ptr_eq(kept, image));
        if let Some((_, texture)) = known {
            return texture.clone();
        }
        let size = [image.width() as usize, image.height() as usize];
        let pixels = ColorImage::from_rgba_premultiplied(size, image.data());
        ui.ctx()
            .load_texture("effects-preview", pixels, TextureOptions::LINEAR)
    }
}

impl Running {
    fn new(style: Style) -> Self {
        let frame = PixelRect::new(0, 0, style.size[0], style.size[1]);
        Self {
            style,
            renderer: Renderer::new(style.cursor, style.keys, frame, style.scale),
            handled: 0,
        }
    }
}

/// A light and a dark half, so the colours can be judged on both.
fn paint_backdrop(ui: &Ui, area: Rect) {
    let painter = ui.painter();
    painter.rect_filled(area, 6.0, Color32::from_gray(70));
    let light = Rect::from_min_max(pos2(area.center().x, area.min.y), area.max);
    let right_corners = CornerRadius {
        ne: 6,
        se: 6,
        ..CornerRadius::ZERO
    };
    painter.rect_filled(light, right_corners, Color32::from_gray(200));
}

fn paint_pointer(ui: &Ui, area: Rect, style: Style) {
    let InputKind::PointerMoved(at) = sample_events(style.size)[0].kind else {
        return;
    };
    let tip = area.min + vec2(at.x as f32, at.y as f32) / style.scale;
    let rect = Rect::from_min_size(tip, vec2(POINTER_PT, POINTER_PT));
    icons::image(ui.ctx(), Icon::Select, POINTER_PT)
        .tint(Color32::BLACK)
        .paint_at(ui, rect);
}
