//! Puts the captured frame and the effect sprites on the output canvas with Direct2D.

use super::d3d::Gpu;
use super::fail::Context;
use crate::Result;
use crate::effects::{Pixmap, Sprite};
use std::sync::Arc;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_INTERPOLATION_MODE_LINEAR, D2D1CreateFactory, ID2D1Bitmap1, ID2D1DeviceContext,
    ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D11::{D3D11_BOX, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
};
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};
use windows::core::Interface;

/// Whether two frames have the same overlays.
pub(super) fn same(a: &[Sprite], b: &[Sprite]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| (a.x, a.y) == (b.x, b.y) && Arc::ptr_eq(&a.image, &b.image))
}

/// Where the source lands on the canvas: offset and factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placement {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

impl Placement {
    /// Centred and as large as fits, keeping the aspect ratio; exactly 1:1 when sizes match.
    pub(super) fn fit(source: (u32, u32), canvas: (u32, u32)) -> Self {
        // An odd source loses its last row or column instead of being scaled by a fraction.
        if (source.0 & !1, source.1 & !1) == canvas {
            return Self {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            };
        }
        let zoom = (canvas.0 as f32 / source.0 as f32).min(canvas.1 as f32 / source.1 as f32);
        Self {
            x: (canvas.0 as f32 - source.0 as f32 * zoom) / 2.0,
            y: (canvas.1 as f32 - source.1 as f32 * zoom) / 2.0,
            zoom,
        }
    }
}

/// The copy of the newest frame, kept so that effects can be redrawn while the screen is still.
struct Source {
    texture: ID3D11Texture2D,
    bitmap: ID2D1Bitmap1,
    size: (u32, u32),
}

pub(super) struct Compositor {
    gpu: Gpu,
    context: ID2D1DeviceContext,
    pub canvas: ID3D11Texture2D,
    target: ID2D1Bitmap1,
    size: (u32, u32),
    source: Option<Source>,
    /// Uploaded sprites of the last frame. Holding the `Arc` keeps its address unique.
    sprites: Vec<(Arc<Pixmap>, ID2D1Bitmap1)>,
}

impl Compositor {
    pub(super) fn new(gpu: &Gpu, width: u32, height: u32) -> Result<Self> {
        let context = device_context(gpu)?;
        let canvas = gpu.texture(width, height, DXGI_FORMAT_B8G8R8A8_UNORM)?;
        let target = surface_bitmap(
            &context,
            &canvas,
            D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        )?;
        Ok(Self {
            gpu: gpu.clone(),
            context,
            canvas,
            target,
            size: (width, height),
            source: None,
            sprites: Vec::new(),
        })
    }

    /// Copies `area` (left, top, width, height) of `texture`, which stays on the GPU.
    pub(super) fn set_source(
        &mut self,
        texture: &ID3D11Texture2D,
        area: (u32, u32, u32, u32),
    ) -> Result<()> {
        let (x, y, width, height) = area;
        if self
            .source
            .as_ref()
            .is_none_or(|s| s.size != (width, height))
        {
            self.source = Some(self.new_source(width, height)?);
        }
        let Some(source) = &self.source else {
            return Ok(());
        };
        let area = D3D11_BOX {
            left: x,
            top: y,
            front: 0,
            right: x + width,
            bottom: y + height,
            back: 1,
        };
        // SAFETY: the box lies inside both textures, which have the same format.
        unsafe {
            self.gpu.context.CopySubresourceRegion(
                &source.texture,
                0,
                0,
                0,
                0,
                texture,
                0,
                Some(&area),
            );
        }
        Ok(())
    }

    pub(super) fn placement(&self) -> Option<Placement> {
        self.source
            .as_ref()
            .map(|s| Placement::fit(s.size, self.size))
    }

    pub(super) fn draw(&mut self, sprites: &[Sprite]) -> Result<()> {
        self.upload(sprites)?;
        // SAFETY: the context, target and bitmaps belong to the same Direct2D device.
        unsafe {
            self.context.SetTarget(&self.target);
            self.context.BeginDraw();
            self.context.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            }));
            self.draw_source();
            for sprite in sprites {
                self.draw_sprite(sprite);
            }
            let drawn = self.context.EndDraw(None, None);
            self.context.SetTarget(None);
            drawn.during("draw a frame")
        }
    }

    unsafe fn draw_source(&self) {
        let Some(source) = &self.source else {
            return;
        };
        let at = Placement::fit(source.size, self.size);
        let area = rect(
            at.x,
            at.y,
            source.size.0 as f32 * at.zoom,
            source.size.1 as f32 * at.zoom,
        );
        // SAFETY: called between BeginDraw and EndDraw.
        unsafe { self.draw_bitmap(&source.bitmap, &area) };
    }

    unsafe fn draw_sprite(&self, sprite: &Sprite) {
        let found = self
            .sprites
            .iter()
            .find(|(image, _)| Arc::ptr_eq(image, &sprite.image));
        let Some((image, bitmap)) = found else {
            return;
        };
        let area = rect(
            sprite.x as f32,
            sprite.y as f32,
            image.width() as f32,
            image.height() as f32,
        );
        // SAFETY: called between BeginDraw and EndDraw.
        unsafe { self.draw_bitmap(bitmap, &area) };
    }

    unsafe fn draw_bitmap(&self, bitmap: &ID2D1Bitmap1, area: &D2D_RECT_F) {
        // SAFETY: the caller is inside a draw pass.
        unsafe {
            self.context.DrawBitmap(
                bitmap,
                Some(area),
                1.0,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
    }

    /// Keeps one GPU bitmap per sprite image and drops those no longer drawn.
    fn upload(&mut self, sprites: &[Sprite]) -> Result<()> {
        self.sprites
            .retain(|(image, _)| sprites.iter().any(|s| Arc::ptr_eq(image, &s.image)));
        for sprite in sprites {
            if self
                .sprites
                .iter()
                .any(|(image, _)| Arc::ptr_eq(image, &sprite.image))
            {
                continue;
            }
            let bitmap = self.sprite_bitmap(&sprite.image)?;
            self.sprites.push((sprite.image.clone(), bitmap));
        }
        Ok(())
    }

    fn sprite_bitmap(&self, image: &Pixmap) -> Result<ID2D1Bitmap1> {
        let size = D2D_SIZE_U {
            width: image.width(),
            height: image.height(),
        };
        let properties = properties(
            DXGI_FORMAT_R8G8B8A8_UNORM,
            D2D1_ALPHA_MODE_PREMULTIPLIED,
            D2D1_BITMAP_OPTIONS_NONE,
        );
        // SAFETY: the pixmap holds `width * 4` bytes for each of `height` rows.
        unsafe {
            self.context.CreateBitmap(
                size,
                Some(image.data().as_ptr().cast()),
                image.width() * 4,
                &properties,
            )
        }
        .during("upload an effect")
    }

    fn new_source(&self, width: u32, height: u32) -> Result<Source> {
        let texture = self
            .gpu
            .texture(width, height, DXGI_FORMAT_B8G8R8A8_UNORM)?;
        let bitmap = surface_bitmap(&self.context, &texture, D2D1_BITMAP_OPTIONS_NONE)?;
        Ok(Source {
            texture,
            bitmap,
            size: (width, height),
        })
    }
}

fn device_context(gpu: &Gpu) -> Result<ID2D1DeviceContext> {
    let dxgi: IDXGIDevice = gpu.device.cast().during("share the device")?;
    // SAFETY: the factory and device are used on this thread only.
    unsafe {
        let factory: ID2D1Factory1 =
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).during("start Direct2D")?;
        factory
            .CreateDevice(&dxgi)
            .and_then(|device| device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE))
            .during("start Direct2D")
    }
}

fn surface_bitmap(
    context: &ID2D1DeviceContext,
    texture: &ID3D11Texture2D,
    options: windows::Win32::Graphics::Direct2D::D2D1_BITMAP_OPTIONS,
) -> Result<ID2D1Bitmap1> {
    let surface: IDXGISurface = texture.cast().during("use a texture")?;
    let properties = properties(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_IGNORE, options);
    // SAFETY: the surface is a BGRA texture of this device.
    unsafe { context.CreateBitmapFromDxgiSurface(&surface, Some(&properties)) }
        .during("use a texture")
}

fn properties(
    format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
    alpha: windows::Win32::Graphics::Direct2D::Common::D2D1_ALPHA_MODE,
    options: windows::Win32::Graphics::Direct2D::D2D1_BITMAP_OPTIONS,
) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format,
            alphaMode: alpha,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: options,
        ..D2D1_BITMAP_PROPERTIES1::default()
    }
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}
