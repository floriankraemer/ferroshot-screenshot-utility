//! The privacy permissions of macOS.

use super::objc;
use crate::{RecordError, Result};
use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_graphics::{
    CGPreflightListenEventAccess, CGPreflightScreenCaptureAccess, CGRequestListenEventAccess,
    CGRequestScreenCaptureAccess,
};
use objc2_foundation::{NSOperatingSystemVersion, NSProcessInfo};
use std::sync::mpsc;

/// ScreenCaptureKit delivers system audio since macOS 13.
pub fn os_supported() -> bool {
    let minimum = NSOperatingSystemVersion {
        majorVersion: 13,
        minorVersion: 0,
        patchVersion: 0,
    };
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(minimum)
}

pub fn input_monitoring_granted() -> bool {
    CGPreflightListenEventAccess()
}

pub fn require_screen_recording() -> Result<()> {
    if CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() {
        return Ok(());
    }
    Err(denied("Screen Recording"))
}

pub fn require_input_monitoring() -> Result<()> {
    if input_monitoring_granted() || CGRequestListenEventAccess() {
        return Ok(());
    }
    Err(denied("Input Monitoring"))
}

pub fn require_microphone() -> Result<()> {
    // SAFETY: a constant of AVFoundation, present on every supported macOS.
    let audio = unsafe { AVMediaTypeAudio }.ok_or_else(|| objc::backend("no audio media type"))?;
    // SAFETY: a class method without preconditions for the audio media type.
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) };
    if status == AVAuthorizationStatus::Authorized {
        return Ok(());
    }
    if status != AVAuthorizationStatus::NotDetermined {
        return Err(denied("Microphone"));
    }
    let (sender, receiver) = mpsc::channel();
    let handler = RcBlock::new(move |granted: Bool| {
        let _ = sender.send(granted.as_bool());
    });
    // SAFETY: the handler is copied by the framework and may run on any queue.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &handler) };
    if objc::wait(&receiver, "the microphone permission request")? {
        return Ok(());
    }
    Err(denied("Microphone"))
}

fn denied(permission: &str) -> RecordError {
    RecordError::PermissionDenied(format!(
        "allow {permission} for this app in System Settings > Privacy & Security"
    ))
}
