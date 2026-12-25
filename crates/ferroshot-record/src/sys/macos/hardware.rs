//! Whether VideoToolbox can encode H.264 of a given size in hardware.

use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};
use std::ffi::c_void;
use std::ptr;

/// `kCMVideoCodecType_H264`, the four-character code `avc1`.
const H264: u32 = u32::from_be_bytes(*b"avc1");

/// Value of `kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder`.
pub const REQUIRE_HARDWARE: &str = "RequireHardwareAcceleratedVideoEncoder";

#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    fn VTCompressionSessionCreate(
        allocator: *const c_void,
        width: i32,
        height: i32,
        codec_type: u32,
        encoder_specification: *const c_void,
        source_image_buffer_attributes: *const c_void,
        compressed_data_allocator: *const c_void,
        output_callback: *const c_void,
        output_callback_ref_con: *mut c_void,
        compression_session_out: *mut *mut CFType,
    ) -> i32;
    fn VTCompressionSessionInvalidate(session: *const CFType);
}

pub fn available(width: u32, height: u32) -> bool {
    let key = CFString::from_str(REQUIRE_HARDWARE);
    let specification = CFDictionary::from_slices(&[&*key], &[CFBoolean::new(true)]);
    let mut session: *mut CFType = ptr::null_mut();
    // SAFETY: null is allowed for every pointer argument but the out pointer, and without an
    // output callback the session is never fed frames.
    let status = unsafe {
        VTCompressionSessionCreate(
            ptr::null(),
            width as i32,
            height as i32,
            H264,
            ptr::from_ref::<CFDictionary<CFString, CFBoolean>>(&specification).cast(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            &mut session,
        )
    };
    let Some(session) = ptr::NonNull::new(session).filter(|_| status == 0) else {
        return false;
    };
    // SAFETY: the create function returned a session we own (+1).
    let session = unsafe { CFRetained::from_raw(session) };
    // SAFETY: the session is valid until the release that follows.
    unsafe { VTCompressionSessionInvalidate(&*session) };
    true
}
