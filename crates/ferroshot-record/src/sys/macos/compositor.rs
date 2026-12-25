//! Blends effect sprites over a frame with CoreImage, which renders with Metal.

use super::objc;
use crate::effects::{Pixmap, Sprite};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CGAffineTransform, CGPoint, CGRect, CGSize};
use objc2_core_image::{
    CIContext, CIContextOption, CIImage, CIImageOption, kCIContextWorkingColorSpace,
    kCIFormatRGBA8, kCIImageColorSpace,
};
use objc2_core_video::{CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetWidth};
use objc2_foundation::{NSData, NSDictionary, NSNull};
use std::sync::Arc;

pub struct Compositor {
    context: Retained<CIContext>,
    /// Tells CoreImage not to colour-match, so effects blend like on the other systems.
    unmanaged: Retained<NSDictionary<CIImageOption, AnyObject>>,
    /// Textures of the sprites in the previous frame.
    textures: Vec<(Arc<Pixmap>, Retained<CIImage>)>,
}

impl Compositor {
    pub fn new() -> Self {
        let null = NSNull::null();
        // SAFETY: constants of CoreImage; NSNull is the documented value to disable colour
        // management.
        let (context, unmanaged) = unsafe {
            let working: &CIContextOption = kCIContextWorkingColorSpace;
            let options = NSDictionary::from_slices(&[working], &[&*null as &AnyObject]);
            let image: &CIImageOption = kCIImageColorSpace;
            (
                CIContext::contextWithOptions(Some(&options)),
                NSDictionary::from_slices(&[image], &[&*null as &AnyObject]),
            )
        };
        Self {
            context,
            unmanaged,
            textures: Vec::new(),
        }
    }

    /// Draws `frame` with `sprites` on top into `out`, which has the same size.
    pub fn compose(&mut self, frame: &CVPixelBuffer, sprites: &[Sprite], out: &CVPixelBuffer) {
        let (width, height) = (CVPixelBufferGetWidth(out), CVPixelBufferGetHeight(out));
        // SAFETY: the buffer is a BGRA frame and the options hold a valid value.
        let mut image =
            unsafe { CIImage::imageWithCVPixelBuffer_options(frame, Some(&self.unmanaged)) };
        let mut textures = Vec::with_capacity(sprites.len());
        for sprite in sprites {
            let texture = self.texture(&sprite.image);
            // CoreImage has its origin at the bottom left.
            let y = height as f64 - f64::from(sprite.y) - f64::from(sprite.image.height());
            let place = CGAffineTransform {
                a: 1.0,
                b: 0.0,
                c: 0.0,
                d: 1.0,
                tx: f64::from(sprite.x),
                ty: y,
            };
            // SAFETY: pure image operations.
            image = unsafe {
                texture
                    .imageByApplyingTransform(place)
                    .imageByCompositingOverImage(&image)
            };
            textures.push((sprite.image.clone(), texture));
        }
        self.textures = textures;
        let bounds = CGRect::new(
            CGPoint::new(0.0, 0.0),
            CGSize::new(width as f64, height as f64),
        );
        // SAFETY: the output buffer is an IOSurface-backed BGRA buffer of these bounds.
        unsafe {
            self.context
                .render_toCVPixelBuffer_bounds_colorSpace(&image, out, bounds, None);
        }
    }

    fn texture(&self, pixmap: &Arc<Pixmap>) -> Retained<CIImage> {
        if let Some((_, image)) = self.textures.iter().find(|(p, _)| Arc::ptr_eq(p, pixmap)) {
            return image.clone();
        }
        objc::autoreleased(|| {
            let data = NSData::with_bytes(pixmap.data());
            let size = CGSize::new(f64::from(pixmap.width()), f64::from(pixmap.height()));
            // SAFETY: the data holds premultiplied RGBA rows of the announced size.
            unsafe {
                CIImage::imageWithBitmapData_bytesPerRow_size_format_colorSpace(
                    &data,
                    pixmap.width() as usize * 4,
                    size,
                    kCIFormatRGBA8,
                    None,
                )
            }
        })
    }
}
