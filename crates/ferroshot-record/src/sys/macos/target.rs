//! Turns a [`Target`] into what ScreenCaptureKit captures. Positions of macOS are points in the
//! global display space; video pixels and the virtual desktop of the core are derived from them.

use super::objc::{self, SendRef};
use crate::{Permission, RecordError, Rect, Result, Target};
use block2::RcBlock;
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_core_foundation::{
    CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGEvent,
    CGGetActiveDisplayList, CGMainDisplayID, CGRectMakeWithDictionaryRepresentation,
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowBounds, kCGWindowLayer,
    kCGWindowNumber, kCGWindowOwnerPID,
};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{SCContentFilter, SCDisplay, SCShareableContent};
use std::sync::mpsc;

pub struct Source {
    pub filter: Retained<SCContentFilter>,
    /// Video size in pixels, even as H.264 requires.
    pub width: u32,
    pub height: u32,
    /// Video pixels per point.
    pub scale: f64,
    /// Top-left corner of the captured area in global points.
    pub origin: CGPoint,
    /// The part of the display to capture, in points relative to it.
    pub crop: Option<CGRect>,
    /// Set for window capture, whose origin moves with the window.
    pub window: Option<u32>,
}

pub fn resolve(target: Target) -> Result<Source> {
    let content = shareable_content()?;
    match target {
        Target::Monitor(id) => monitor(&content, id),
        Target::Region(rect) => region(&content, rect),
        Target::CurrentMonitor => monitor(&content, current_display()),
        Target::ActiveWindow => window(&content, frontmost_window(None)),
        Target::WindowUnderCursor => {
            let under_pointer = pointer().and_then(|at| frontmost_window(Some(at)));
            window(&content, under_pointer)
        }
    }
}

fn shareable_content() -> Result<Retained<SCShareableContent>> {
    let (sender, receiver) = mpsc::channel();
    let handler = RcBlock::new(
        move |content: *mut SCShareableContent, _error: *mut NSError| {
            // SAFETY: the framework passes a valid object or nil.
            let content = unsafe { Retained::retain(content) };
            let _ = sender.send(content.map(SendRef));
        },
    );
    // SAFETY: the handler is copied by the framework and may run on any queue.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            true, true, &handler,
        );
    }
    objc::wait(&receiver, "the list of screens")?
        .map(|content| content.0)
        .ok_or(RecordError::PermissionDenied(Permission::ScreenRecording))
}

fn monitor(content: &SCShareableContent, id: u32) -> Result<Source> {
    let display = display(content, id)?;
    let bounds = CGDisplayBounds(id);
    let scale = scale_of(id);
    Ok(display_source(&display, bounds.origin, bounds.size, scale))
}

fn region(content: &SCShareableContent, rect: Rect) -> Result<Source> {
    let ids = active_displays();
    // The core multiplies points by the largest display scale to get virtual desktop pixels.
    let factor = ids.iter().copied().map(scale_of).fold(1.0, f64::max);
    let wanted = CGRect::new(
        CGPoint::new(f64::from(rect.x) / factor, f64::from(rect.y) / factor),
        CGSize::new(f64::from(rect.w) / factor, f64::from(rect.h) / factor),
    );
    let (id, part) = ids
        .iter()
        .filter_map(|&id| Some((id, intersection(wanted, CGDisplayBounds(id))?)))
        .max_by(|a, b| area(a.1).total_cmp(&area(b.1)))
        .ok_or_else(|| objc::backend("the region is outside every screen"))?;
    let display = display(content, id)?;
    let bounds = CGDisplayBounds(id);
    let mut source = display_source(&display, part.origin, part.size, scale_of(id));
    let relative = CGPoint::new(
        part.origin.x - bounds.origin.x,
        part.origin.y - bounds.origin.y,
    );
    source.crop = Some(CGRect::new(relative, part.size));
    Ok(source)
}

fn display_source(display: &SCDisplay, origin: CGPoint, size: CGSize, scale: f64) -> Source {
    // SAFETY: the display comes from the shareable content and the window list is empty.
    let filter = unsafe {
        SCContentFilter::initWithDisplay_excludingWindows(
            SCContentFilter::alloc(),
            display,
            &NSArray::new(),
        )
    };
    Source {
        filter,
        width: even(size.width * scale),
        height: even(size.height * scale),
        scale,
        origin,
        crop: None,
        window: None,
    }
}

fn window(content: &SCShareableContent, picked: Option<(u32, CGRect)>) -> Result<Source> {
    let (id, bounds) = picked.ok_or(RecordError::NoWindow)?;
    // SAFETY: plain property reads of the shareable content.
    let window = unsafe { content.windows() }
        .iter()
        .find(|window| unsafe { window.windowID() } == id)
        .ok_or(RecordError::NoWindow)?;
    // SAFETY: the window comes from the shareable content.
    let filter = unsafe {
        SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window)
    };
    let scale = scale_at(bounds.origin);
    Ok(Source {
        filter,
        width: even(bounds.size.width * scale),
        height: even(bounds.size.height * scale),
        scale,
        origin: bounds.origin,
        crop: None,
        window: Some(id),
    })
}

fn display(content: &SCShareableContent, id: u32) -> Result<Retained<SCDisplay>> {
    // SAFETY: plain property reads of the shareable content.
    unsafe { content.displays() }
        .iter()
        .find(|display| unsafe { display.displayID() } == id)
        .ok_or_else(|| objc::backend("the screen is not connected"))
}

fn active_displays() -> Vec<CGDirectDisplayID> {
    let mut ids = [0; 32];
    let mut count = 0;
    // SAFETY: the buffer holds as many ids as announced.
    unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
    ids.iter().copied().take(count as usize).collect()
}

fn scale_of(id: CGDirectDisplayID) -> f64 {
    let Some(mode) = CGDisplayCopyDisplayMode(id) else {
        return 1.0;
    };
    let points = CGDisplayMode::width(Some(&mode)).max(1);
    CGDisplayMode::pixel_width(Some(&mode)) as f64 / points as f64
}

fn scale_at(point: CGPoint) -> f64 {
    display_at(point).map_or(1.0, scale_of)
}

fn display_at(point: CGPoint) -> Option<CGDirectDisplayID> {
    active_displays()
        .into_iter()
        .find(|&id| covers(CGDisplayBounds(id), point))
}

fn current_display() -> CGDirectDisplayID {
    pointer()
        .and_then(display_at)
        .unwrap_or_else(|| CGMainDisplayID())
}

fn pointer() -> Option<CGPoint> {
    let event = CGEvent::new(None)?;
    Some(CGEvent::location(Some(&event)))
}

fn covers(rect: CGRect, point: CGPoint) -> bool {
    intersection(rect, CGRect::new(point, CGSize::new(1.0, 1.0))).is_some()
}

fn intersection(a: CGRect, b: CGRect) -> Option<CGRect> {
    let x = a.origin.x.max(b.origin.x);
    let y = a.origin.y.max(b.origin.y);
    let width = (a.origin.x + a.size.width).min(b.origin.x + b.size.width) - x;
    let height = (a.origin.y + a.size.height).min(b.origin.y + b.size.height) - y;
    let overlaps = width > 0.0 && height > 0.0;
    overlaps.then(|| CGRect::new(CGPoint::new(x, y), CGSize::new(width, height)))
}

fn area(rect: CGRect) -> f64 {
    rect.size.width * rect.size.height
}

fn even(pixels: f64) -> u32 {
    (pixels.round() as u32 & !1).max(2)
}

type WindowInfo = CFDictionary<CFString, CFType>;

fn window_list(option: CGWindowListOption, id: u32) -> Vec<CFRetained<WindowInfo>> {
    let Some(list) = CGWindowListCopyWindowInfo(option, id) else {
        return Vec::new();
    };
    // SAFETY: the window list is an array of dictionaries with string keys.
    let list = unsafe { list.cast_unchecked::<WindowInfo>() };
    list.iter().collect()
}

fn number(info: &WindowInfo, key: &CFString) -> Option<i64> {
    info.get(key)?.downcast_ref::<CFNumber>()?.as_i64()
}

fn bounds_of(info: &WindowInfo) -> Option<CGRect> {
    // SAFETY: a constant of CoreGraphics.
    let value = info.get(unsafe { kCGWindowBounds })?;
    let dictionary = value.downcast_ref::<CFDictionary>()?;
    let mut rect = CGRect::default();
    // SAFETY: `rect` is a valid out pointer.
    let ok = unsafe { CGRectMakeWithDictionaryRepresentation(Some(dictionary), &mut rect) };
    ok.then_some(rect)
}

/// The window list is ordered front to back; layer 0 holds normal windows. Our own windows are
/// skipped, because the record button was just clicked in one of them. With a point, the window has
/// to cover it.
fn frontmost_window(at: Option<CGPoint>) -> Option<(u32, CGRect)> {
    let option =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let own = i64::from(std::process::id());
    // SAFETY: constants of CoreGraphics.
    let (layer, owner, id) = unsafe { (kCGWindowLayer, kCGWindowOwnerPID, kCGWindowNumber) };
    window_list(option, 0)
        .iter()
        .filter(|info| number(info, layer) == Some(0) && number(info, owner) != Some(own))
        .filter_map(|info| Some((u32::try_from(number(info, id)?).ok()?, bounds_of(info)?)))
        .find(|&(_, bounds)| at.is_none_or(|at| covers(bounds, at)))
}

pub fn window_origin(id: u32) -> Option<CGPoint> {
    let list = window_list(CGWindowListOption::OptionIncludingWindow, id);
    Some(bounds_of(list.first()?)?.origin)
}
