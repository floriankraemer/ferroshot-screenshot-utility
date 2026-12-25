//! Audio samples between Core Media sample buffers and interleaved `f32`.

use super::objc;
use crate::Result;
use crate::audio::{CHANNELS, InputFormat, SAMPLE_RATE};
use objc2_core_audio_types::{
    AudioBuffer, AudioBufferList, AudioStreamBasicDescription, kAudioFormatFlagIsFloat,
    kAudioFormatFlagIsNonInterleaved, kAudioFormatFlagIsPacked, kAudioFormatLinearPCM,
};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{
    CMAudioFormatDescriptionCreate, CMAudioFormatDescriptionGetStreamBasicDescription,
    CMAudioSampleBufferCreateReadyWithPacketDescriptions, CMBlockBuffer, CMFormatDescription,
    CMSampleBuffer, CMTime,
};
use std::ptr::{self, NonNull};

const BUFFERS: usize = 8;
const FRAME_BYTES: usize = CHANNELS * size_of::<f32>();

/// An `AudioBufferList` with room for more than its one declared buffer.
#[repr(C)]
struct BufferList {
    list: AudioBufferList,
    _more: [AudioBuffer; BUFFERS - 1],
}

/// `None` for anything but 32-bit float PCM, which both capture APIs are configured to deliver.
pub fn read(sample: &CMSampleBuffer) -> Option<(InputFormat, Vec<f32>)> {
    // SAFETY: plain reads of a live sample buffer.
    let description = unsafe { sample.format_description() }?;
    // SAFETY: returns null for non-audio descriptions.
    let asbd = unsafe { CMAudioFormatDescriptionGetStreamBasicDescription(&description).as_ref() }?;
    let float = asbd.mFormatFlags & kAudioFormatFlagIsFloat != 0 && asbd.mBitsPerChannel == 32;
    if !float || asbd.mChannelsPerFrame == 0 {
        return None;
    }
    let format = InputFormat {
        sample_rate: asbd.mSampleRate as u32,
        channels: u16::try_from(asbd.mChannelsPerFrame).ok()?,
    };
    Some((format, samples(sample)?))
}

fn samples(sample: &CMSampleBuffer) -> Option<Vec<f32>> {
    // SAFETY: an all-zero buffer list is valid and gets overwritten.
    let mut storage: BufferList = unsafe { std::mem::zeroed() };
    let mut block: *mut CMBlockBuffer = ptr::null_mut();
    // SAFETY: the list pointer covers `size_of::<BufferList>()` bytes.
    let status = unsafe {
        sample.audio_buffer_list_with_retained_block_buffer(
            ptr::null_mut(),
            (&raw mut storage).cast(),
            size_of::<BufferList>(),
            None,
            None,
            0,
            &mut block,
        )
    };
    // SAFETY: a returned block buffer is retained for us; it keeps the data alive until dropped.
    let _block = NonNull::new(block).map(|b| unsafe { CFRetained::from_raw(b) });
    if status != 0 {
        return None;
    }
    let count = (storage.list.mNumberBuffers as usize).min(BUFFERS);
    let first = (&raw const storage).cast::<u8>();
    // SAFETY: the buffers follow each other after the offset of `mBuffers`, `count` of them.
    let buffers: &[AudioBuffer] = unsafe {
        let offset = std::mem::offset_of!(AudioBufferList, mBuffers);
        std::slice::from_raw_parts(first.add(offset).cast(), count)
    };
    Some(interleave(&buffers.iter().map(floats).collect::<Vec<_>>()))
}

fn floats(buffer: &AudioBuffer) -> &[f32] {
    if buffer.mData.is_null() {
        return &[];
    }
    let length = buffer.mDataByteSize as usize / size_of::<f32>();
    // SAFETY: Core Audio aligns float data and `mDataByteSize` gives its length.
    unsafe { std::slice::from_raw_parts(buffer.mData.cast(), length) }
}

/// One buffer is already interleaved; several are one channel each.
fn interleave(planes: &[&[f32]]) -> Vec<f32> {
    if let [only] = planes {
        return only.to_vec();
    }
    let frames = planes.iter().map(|p| p.len()).min().unwrap_or(0);
    (0..frames)
        .flat_map(|frame| planes.iter().map(move |plane| plane[frame]))
        .collect()
}

/// A sample buffer of 48 kHz stereo audio that starts at sample frame `start`.
pub fn sample_buffer(samples: &[f32], start: u64) -> Result<CFRetained<CMSampleBuffer>> {
    let frames = samples.len() / CHANNELS;
    let block = block_buffer(samples)?;
    let format = stereo_format()?;
    let mut out: *mut CMSampleBuffer = ptr::null_mut();
    // SAFETY: a plain value constructor.
    let pts = unsafe { CMTime::new(start as i64, SAMPLE_RATE as i32) };
    // SAFETY: the block holds `frames` frames of the described format; PCM needs no packet
    // descriptions.
    let status = unsafe {
        CMAudioSampleBufferCreateReadyWithPacketDescriptions(
            None,
            &block,
            &format,
            frames as _,
            pts,
            ptr::null(),
            NonNull::from(&mut out),
        )
    };
    owned(out, status, "cannot create an audio buffer")
}

fn block_buffer(samples: &[f32]) -> Result<CFRetained<CMBlockBuffer>> {
    let length = size_of_val(samples);
    let mut out: *mut CMBlockBuffer = ptr::null_mut();
    // SAFETY: a null memory block with the default allocator makes Core Media allocate
    // `length` bytes; flag 1 is `kCMBlockBufferAssureMemoryNowFlag`.
    let status = unsafe {
        CMBlockBuffer::create_with_memory_block(
            None,
            ptr::null_mut(),
            length,
            None,
            ptr::null(),
            0,
            length,
            1,
            NonNull::from(&mut out),
        )
    };
    let block = owned(out, status, "cannot allocate audio memory")?;
    let source = NonNull::from(samples).cast();
    // SAFETY: source and destination both hold `length` bytes.
    let status = unsafe { CMBlockBuffer::replace_data_bytes(source, &block, 0, length) };
    if status != 0 {
        return Err(objc::backend("cannot copy audio"));
    }
    Ok(block)
}

fn stereo_format() -> Result<CFRetained<CMFormatDescription>> {
    let mut asbd = AudioStreamBasicDescription {
        mSampleRate: f64::from(SAMPLE_RATE),
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
        mBytesPerPacket: FRAME_BYTES as u32,
        mFramesPerPacket: 1,
        mBytesPerFrame: FRAME_BYTES as u32,
        mChannelsPerFrame: CHANNELS as u32,
        mBitsPerChannel: 32,
        mReserved: 0,
    };
    debug_assert_eq!(asbd.mFormatFlags & kAudioFormatFlagIsNonInterleaved, 0);
    let mut out: *const CMFormatDescription = ptr::null();
    // SAFETY: the description outlives the call; no channel layout or magic cookie is passed.
    let status = unsafe {
        CMAudioFormatDescriptionCreate(
            None,
            NonNull::from(&mut asbd),
            0,
            ptr::null(),
            0,
            ptr::null(),
            None,
            NonNull::from(&mut out),
        )
    };
    owned(out.cast_mut(), status, "cannot describe the audio format")
}

/// Takes over the +1 reference a Core Media create function returned.
fn owned<T: objc2_core_foundation::Type>(
    pointer: *mut T,
    status: i32,
    what: &str,
) -> Result<CFRetained<T>> {
    let pointer = NonNull::new(pointer)
        .filter(|_| status == 0)
        .ok_or_else(|| objc::backend(what))?;
    // SAFETY: a create function returned a reference we own.
    Ok(unsafe { CFRetained::from_raw(pointer) })
}
