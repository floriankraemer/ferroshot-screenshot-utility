//! The system pointer: where it is and what it looks like. Layer mode records the video without
//! it and stores its shapes beside the video.

use crate::PointerImage;
use ferroshot_core::geometry::Point;
use std::sync::Arc;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetObjectW, HBITMAP, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, GetCursorInfo, GetCursorPos, GetIconInfo,
    HICON, ICONINFO,
};

pub(super) fn position() -> Option<(i32, i32)> {
    let mut at = POINT::default();
    // SAFETY: `at` is writable.
    unsafe { GetCursorPos(&mut at) }.ok()?;
    Some((at.x, at.y))
}

/// Reports the pointer shape when it changes; `None` inside means hidden.
#[derive(Default)]
pub(super) struct Shape {
    handle: Option<isize>,
}

impl Shape {
    pub(super) fn changed(&mut self) -> Option<Option<Arc<PointerImage>>> {
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..CURSORINFO::default()
        };
        // SAFETY: `info` has its size set.
        unsafe { GetCursorInfo(&mut info) }.ok()?;
        let visible = info.flags.0 & CURSOR_SHOWING.0 != 0;
        let handle = if visible { info.hCursor.0 as isize } else { 0 };
        if self.handle == Some(handle) {
            return None;
        }
        self.handle = Some(handle);
        Some(
            visible
                .then(|| image(HICON(info.hCursor.0)))
                .flatten()
                .map(Arc::new),
        )
    }
}

fn image(cursor: HICON) -> Option<PointerImage> {
    let mut icon = ICONINFO::default();
    // SAFETY: on success the caller owns both bitmaps of `icon`; they are deleted below.
    unsafe {
        GetIconInfo(cursor, &mut icon).ok()?;
        let size = size_of_icon(&icon);
        let _ = DeleteObject(icon.hbmColor.into());
        let _ = DeleteObject(icon.hbmMask.into());
        let (width, height) = size?;
        // Drawn over black and over white, the difference gives the transparency.
        let black = drawn(cursor, width, height, 0x00)?;
        let white = drawn(cursor, width, height, 0xff)?;
        Some(PointerImage {
            width,
            height,
            hotspot: Point {
                x: icon.xHotspot as i32,
                y: icon.yHotspot as i32,
            },
            rgba: straight_alpha(&black, &white),
        })
    }
}

fn size_of_icon(icon: &ICONINFO) -> Option<(u32, u32)> {
    let monochrome = icon.hbmColor.is_invalid();
    let bitmap: HBITMAP = if monochrome {
        icon.hbmMask
    } else {
        icon.hbmColor
    };
    let mut info = BITMAP::default();
    let length = size_of::<BITMAP>() as i32;
    // SAFETY: `info` receives at most `length` bytes.
    let read = unsafe { GetObjectW(bitmap.into(), length, Some((&raw mut info).cast())) };
    // A monochrome cursor stacks its two masks.
    let height = if monochrome {
        info.bmHeight / 2
    } else {
        info.bmHeight
    };
    (read == length && info.bmWidth > 0 && height > 0)
        .then_some((info.bmWidth as u32, height as u32))
}

/// BGRA pixels of the cursor drawn on a grey of the given level.
fn drawn(cursor: HICON, width: u32, height: u32, level: u8) -> Option<Vec<u8>> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Negative: the first row is the top one.
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    };
    let length = width as usize * height as usize * 4;
    let mut bits = std::ptr::null_mut();
    // SAFETY: the section holds `length` bytes until it is deleted, after the copy.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let section = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let pixels = section.ok().and_then(|section| {
            let previous = SelectObject(dc, section.into());
            std::ptr::write_bytes(bits.cast::<u8>(), level, length);
            let drawn = DrawIconEx(
                dc,
                0,
                0,
                cursor,
                width as i32,
                height as i32,
                0,
                None,
                DI_NORMAL,
            );
            let _ = GdiFlush();
            let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), length).to_vec();
            SelectObject(dc, previous);
            let _ = DeleteObject(section.into());
            drawn.is_ok().then_some(pixels)
        });
        let _ = DeleteDC(dc);
        pixels
    }
}

fn straight_alpha(black: &[u8], white: &[u8]) -> Vec<u8> {
    let pixel = |(black, white): (&[u8; 4], &[u8; 4])| {
        // Inverting pixels give a negative difference and become opaque.
        let alpha = 255 - white[1].saturating_sub(black[1]);
        let colour = |channel: u8| {
            (u32::from(channel) * 255)
                .checked_div(u32::from(alpha))
                .unwrap_or(0)
                .min(255) as u8
        };
        [colour(black[2]), colour(black[1]), colour(black[0]), alpha]
    };
    let black = black.as_chunks::<4>().0;
    black
        .iter()
        .zip(white.as_chunks::<4>().0)
        .flat_map(pixel)
        .collect()
}
