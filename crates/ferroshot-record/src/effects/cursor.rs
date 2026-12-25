//! Pointer halo and click ripples.

use super::paint::{fill, paint, stroke};
use super::sprite::Sprite;
use crate::Point;
use ferroshot_core::settings::recording::CursorEffects;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tiny_skia::{PathBuilder, Pixmap};

const RIPPLE: Duration = Duration::from_millis(400);
/// Animation steps of one ripple; one image is cached per step.
pub const RIPPLE_FRAMES: usize = 24;
const RIPPLE_ALPHA: f32 = 0.9;
const MAX_RIPPLES: usize = 8;

#[derive(Debug)]
pub struct CursorFx {
    settings: CursorEffects,
    radius: f32,
    position: Option<Point>,
    ripples: VecDeque<(Point, Duration)>,
    halo: Option<Arc<Pixmap>>,
    frames: [Option<Arc<Pixmap>>; RIPPLE_FRAMES],
}

impl CursorFx {
    pub fn new(settings: CursorEffects, scale: f32) -> Self {
        let radius = settings.radius as f32 * scale;
        let halo = (settings.highlight && settings.opacity > 0)
            .then(|| halo(&settings, radius))
            .flatten();
        Self {
            settings,
            radius,
            position: None,
            ripples: VecDeque::new(),
            halo,
            frames: Default::default(),
        }
    }

    pub fn position(&self) -> Option<Point> {
        self.position
    }

    pub fn move_to(&mut self, to: Point) {
        self.position = Some(to);
    }

    pub fn button(&mut self, at: Point, pressed: bool, time: Duration) {
        self.move_to(at);
        if !pressed || !self.settings.click_animation {
            return;
        }
        if self.ripples.len() == MAX_RIPPLES {
            self.ripples.pop_front();
        }
        self.ripples.push_back((at, time));
    }

    pub fn sprites(&mut self, at: Duration, out: &mut Vec<Sprite>) {
        if let (Some(image), Some(centre)) = (&self.halo, self.position) {
            out.push(centred(centre, image.clone()));
        }
        self.ripples
            .retain(|(_, start)| at.saturating_sub(*start) < RIPPLE);
        for index in 0..self.ripples.len() {
            let (centre, start) = self.ripples[index];
            let step = at.saturating_sub(start).as_nanos() * RIPPLE_FRAMES as u128;
            let frame = (step / RIPPLE.as_nanos()) as usize;
            out.extend(self.ripple(frame).map(|image| centred(centre, image)));
        }
    }

    fn ripple(&mut self, frame: usize) -> Option<Arc<Pixmap>> {
        let frame = frame.min(RIPPLE_FRAMES - 1);
        if self.frames[frame].is_none() {
            let progress = frame as f32 / RIPPLE_FRAMES as f32;
            self.frames[frame] = ring(self.settings.click_colour.0, self.radius, progress);
        }
        self.frames[frame].clone()
    }
}

fn centred(centre: Point, image: Arc<Pixmap>) -> Sprite {
    Sprite {
        x: centre.x.saturating_sub(image.width() as i32 / 2),
        y: centre.y.saturating_sub(image.height() as i32 / 2),
        image,
    }
}

fn canvas(radius: f32) -> Option<(Pixmap, f32)> {
    let side = (radius.ceil() as u32 + 1) * 2;
    Some((Pixmap::new(side, side)?, side as f32 / 2.0))
}

fn halo(settings: &CursorEffects, radius: f32) -> Option<Arc<Pixmap>> {
    let (mut pixmap, centre) = canvas(radius)?;
    let circle = PathBuilder::from_circle(centre, centre, radius)?;
    let alpha = settings.opacity as f32 / 100.0;
    fill(&mut pixmap, &circle, &paint(settings.colour.0, alpha));
    Some(Arc::new(pixmap))
}

/// Ring that expands from inside the halo to beyond it and fades out; `progress` is 0 to 1.
fn ring(colour: [u8; 3], radius: f32, progress: f32) -> Option<Arc<Pixmap>> {
    let eased = 1.0 - (1.0 - progress) * (1.0 - progress);
    let reach = radius * (0.4 + 1.4 * eased);
    let width = (radius * 0.18 * (1.0 - 0.5 * progress)).max(1.0);
    let (mut pixmap, centre) = canvas(reach + width)?;
    let circle = PathBuilder::from_circle(centre, centre, reach)?;
    let alpha = RIPPLE_ALPHA * (1.0 - progress);
    stroke(&mut pixmap, &circle, &paint(colour, alpha), width);
    Some(Arc::new(pixmap))
}
