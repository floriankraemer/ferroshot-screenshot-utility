//! The image of the system pointer, which layer mode records next to the clean video.

use crate::{Point, PointerImage};
use objc2::rc::Retained;
use objc2::{ClassType, msg_send};
use objc2_app_kit::NSCursor;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo};

/// The current pointer in video pixels, `scale` being video pixels per point.
pub fn current(scale: f64) -> Option<PointerImage> {
    // Deprecated in macOS 14 without a replacement that reports the pointer of other apps, so it is
    // sent as a plain message.
    // SAFETY: a class method that returns a cursor or nil.
    let cursor: Option<Retained<NSCursor>> =
        unsafe { msg_send![NSCursor::class(), currentSystemCursor] };
    let cursor = cursor?;
    let image = cursor.image();
    let (size, hotspot) = (image.size(), cursor.hotSpot());
    let width = (size.width * scale).round() as u32;
    let height = (size.height * scale).round() as u32;
    let mut bounds = CGRect::new(
        CGPoint::new(0.0, 0.0),
        CGSize::new(width.into(), height.into()),
    );
    // SAFETY: `bounds` is valid for the call; no context or hints.
    let bitmap = unsafe { image.CGImageForProposedRect_context_hints(&mut bounds, None, None) }?;
    let mut rgba = vec![0_u8; width as usize * height as usize * 4];
    let space = CGColorSpace::new_device_rgb()?;
    // SAFETY: the buffer holds `height` rows of `width * 4` bytes and outlives the context.
    let context = unsafe {
        CGBitmapContextCreate(
            rgba.as_mut_ptr().cast(),
            width as usize,
            height as usize,
            8,
            width as usize * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }?;
    let target = CGRect::new(
        CGPoint::new(0.0, 0.0),
        CGSize::new(width.into(), height.into()),
    );
    CGContext::draw_image(Some(&context), target, Some(&bitmap));
    drop(context);
    rgba.as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(unpremultiply);
    Some(PointerImage {
        width,
        height,
        hotspot: Point {
            x: (hotspot.x * scale).round() as i32,
            y: (hotspot.y * scale).round() as i32,
        },
        rgba,
    })
}

fn unpremultiply(pixel: &mut [u8; 4]) {
    let alpha = u16::from(pixel[3]);
    if alpha == 0 {
        return;
    }
    for channel in &mut pixel[..3] {
        *channel = (u16::from(*channel) * 255 / alpha).min(255) as u8;
    }
}
