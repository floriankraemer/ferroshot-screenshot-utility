//! Audio sources: the microphones, plus what the computer plays.

use crate::{AudioDevice, AudioKind};
use objc2::rc::Retained;
use objc2_av_foundation::{
    AVCaptureDevice, AVCaptureDeviceDiscoverySession, AVCaptureDevicePosition, AVMediaTypeAudio,
};
use objc2_foundation::{NSArray, NSString};

/// Settings id of the system audio, which ScreenCaptureKit delivers. No device can have it.
pub const SYSTEM_ID: &str = "system";

pub fn list() -> Vec<AudioDevice> {
    let system = AudioDevice {
        id: SYSTEM_ID.into(),
        name: "System audio".into(),
        kind: AudioKind::System,
    };
    let microphones = microphones().into_iter().map(|device| {
        // SAFETY: plain property reads of a live device.
        let (id, name) = unsafe { (device.uniqueID(), device.localizedName()) };
        AudioDevice {
            id: id.to_string(),
            name: name.to_string(),
            kind: AudioKind::Microphone,
        }
    });
    std::iter::once(system).chain(microphones).collect()
}

fn microphones() -> Vec<Retained<AVCaptureDevice>> {
    // The value of `AVCaptureDeviceTypeMicrophone` before macOS 14 named it that way; spelling it
    // out keeps one code path for macOS 13 and later, and covers external microphones.
    let types =
        NSArray::from_retained_slice(&[NSString::from_str("AVCaptureDeviceTypeBuiltInMicrophone")]);
    // SAFETY: the media type constant exists on every supported macOS, and the array holds
    // device type strings.
    let found = unsafe {
        AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
            &types,
            AVMediaTypeAudio,
            AVCaptureDevicePosition::Unspecified,
        )
        .devices()
    };
    found.iter().collect()
}

pub fn by_id(id: &str) -> Option<Retained<AVCaptureDevice>> {
    // SAFETY: a lookup that returns nil for an unknown id.
    unsafe { AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(id)) }
}
