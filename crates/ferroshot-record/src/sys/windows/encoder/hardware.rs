//! The asynchronous encoder transform of the graphics card, fed with GPU textures.

use super::super::d3d::Gpu;
use super::super::fail::Context;
use super::super::mft::{self, Output};
use super::frame::{self, Input};
use super::settings::{self, Config, Keyframes};
use crate::mp4::Packet;
use crate::{RecordError, Result};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D11::{D3D11_BIND_RENDER_TARGET, D3D11_BIND_VIDEO_ENCODER};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, IMFMediaEventGenerator, IMFSample, IMFShutdown, IMFTransform,
    IMFVideoSampleAllocatorEx, METransformDrainComplete, METransformHaveOutput,
    METransformNeedInput, MF_E_NO_EVENTS_AVAILABLE, MF_E_SAMPLEALLOCATOR_EMPTY,
    MF_EVENT_FLAG_NO_WAIT, MF_SA_D3D11_BINDFLAGS, MF_TRANSFORM_ASYNC_UNLOCK, MFCreateAttributes,
    MFCreateVideoSampleAllocatorEx, MFMediaType_Video, MFT_CATEGORY_VIDEO_ENCODER,
    MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER, MFT_FRIENDLY_NAME_Attribute,
    MFT_MESSAGE_COMMAND_DRAIN, MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER,
    MFT_REGISTER_TYPE_INFO, MFTEnumEx, MFVideoFormat_H264, MFVideoFormat_NV12,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::core::{Interface, PWSTR};

/// Frames the encoder may hold at once; further ones are dropped by the caller.
const POOL: u32 = 8;
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) struct Hardware {
    pub(super) name: String,
    transform: Transform,
    events: IMFMediaEventGenerator,
    allocator: IMFVideoSampleAllocatorEx,
    /// Outstanding input requests of the transform.
    wanted: u32,
    drained: bool,
    config: Config,
    keyframes: Keyframes,
}

/// An asynchronous transform has to be shut down by whoever created it.
struct Transform(IMFTransform);

impl std::ops::Deref for Transform {
    type Target = IMFTransform;

    fn deref(&self) -> &IMFTransform {
        &self.0
    }
}

impl Drop for Transform {
    fn drop(&mut self) {
        if let Ok(transform) = self.0.cast::<IMFShutdown>() {
            // SAFETY: the transform is not used after this.
            let _ = unsafe { transform.Shutdown() };
        }
    }
}

impl Hardware {
    /// The first hardware encoder that accepts this device and format.
    pub(super) fn new(gpu: &Gpu, config: Config) -> Result<Self> {
        let mut failure = RecordError::Unsupported("no hardware encoder".into());
        for activate in candidates()? {
            match Self::open(&activate, gpu, config) {
                Ok(encoder) => return Ok(encoder),
                Err(err) => failure = err,
            }
        }
        Err(failure)
    }

    fn open(activate: &IMFActivate, gpu: &Gpu, config: Config) -> Result<Self> {
        // SAFETY: creates the transform that `activate` describes.
        let transform =
            unsafe { activate.ActivateObject() }.during("start the hardware encoder")?;
        let transform = Transform(transform);
        // SAFETY: standard set-up of an asynchronous transform.
        unsafe {
            let attributes = transform
                .GetAttributes()
                .during("start the hardware encoder")?;
            attributes
                .SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)
                .during("start the hardware encoder")?;
            transform
                .ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, gpu.manager.as_raw() as usize)
                .during("give the encoder the device")?;
        }
        settings::configure(&transform, config)?;
        Ok(Self {
            name: friendly_name(activate),
            events: transform.cast().during("start the hardware encoder")?,
            allocator: allocator(gpu, config)?,
            transform,
            wanted: 0,
            drained: false,
            config,
            keyframes: Keyframes::default(),
        })
    }

    pub(super) fn acquire(&mut self, packets: &mut Vec<Packet>) -> Result<Option<Input>> {
        self.pump(packets)?;
        if self.wanted == 0 {
            return Ok(None);
        }
        // SAFETY: the allocator was initialised for this format.
        match unsafe { self.allocator.AllocateSample() } {
            Ok(sample) => input_of(sample).map(Some),
            Err(err) if err.code() == MF_E_SAMPLEALLOCATOR_EMPTY => Ok(None),
            Err(err) => Err(err).during("get a frame for the encoder"),
        }
    }

    pub(super) fn submit(
        &mut self,
        input: Input,
        pts: Duration,
        packets: &mut Vec<Packet>,
    ) -> Result<()> {
        let Some(sample) = input.sample else {
            return Err(RecordError::Backend("no frame for the encoder".into()));
        };
        self.keyframes.request(&self.transform, pts);
        // SAFETY: the sample holds the converted texture.
        unsafe {
            sample.SetSampleTime(mft::ticks(pts)).during("encode")?;
            sample
                .SetSampleDuration(10_000_000 / i64::from(self.config.fps))
                .during("encode")?;
            self.transform
                .ProcessInput(0, &sample, 0)
                .during("encode")?;
        }
        self.wanted -= 1;
        self.pump(packets)
    }

    pub(super) fn drain(&mut self, packets: &mut Vec<Packet>) -> Result<()> {
        // SAFETY: messages without parameters.
        unsafe {
            self.transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)
                .during("finish encoding")?;
            self.transform
                .ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)
                .during("finish encoding")?;
        }
        let deadline = Instant::now() + DRAIN_TIMEOUT;
        while !self.drained {
            self.pump(packets)?;
            if Instant::now() > deadline {
                return Err(RecordError::Backend("the encoder did not finish".into()));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    /// Handles every pending event without waiting.
    fn pump(&mut self, packets: &mut Vec<Packet>) -> Result<()> {
        loop {
            // SAFETY: the no-wait flag makes this return at once.
            let event = match unsafe { self.events.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
                Ok(event) => event,
                Err(err) if err.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(()),
                Err(err) => return Err(err).during("ask the encoder"),
            };
            // SAFETY: reading the type of an event.
            let kind = unsafe { event.GetType() }.during("ask the encoder")?;
            self.handle(kind as i32, packets)?;
        }
    }

    fn handle(&mut self, kind: i32, packets: &mut Vec<Packet>) -> Result<()> {
        if kind == METransformNeedInput.0 {
            self.wanted += 1;
        } else if kind == METransformHaveOutput.0 {
            self.output(packets)?;
        } else if kind == METransformDrainComplete.0 {
            self.drained = true;
        }
        Ok(())
    }

    fn output(&mut self, packets: &mut Vec<Packet>) -> Result<()> {
        match mft::pull(&self.transform)? {
            Output::Sample(sample) => packets.push(frame::packet(&self.transform, &sample)?),
            Output::NeedsInput => {}
            // The encoder wants its offered format confirmed.
            // SAFETY: stream 0 is the only output.
            Output::FormatChanged => unsafe {
                let media = self
                    .transform
                    .GetOutputAvailableType(0, 0)
                    .during("set up the encoder")?;
                self.transform
                    .SetOutputType(0, &media, 0)
                    .during("set up the encoder")?;
            },
        }
        Ok(())
    }
}

fn input_of(sample: IMFSample) -> Result<Input> {
    let (texture, slice) = mft::texture_of(&sample)?;
    Ok(Input {
        texture,
        slice,
        sample: Some(sample),
    })
}

/// Whether Windows knows a hardware H.264 encoder.
pub(super) fn available() -> bool {
    candidates().is_ok_and(|found| !found.is_empty())
}

fn allocator(gpu: &Gpu, config: Config) -> Result<IMFVideoSampleAllocatorEx> {
    let media = settings::video_type(&MFVideoFormat_NV12, config)?;
    let mut raw = std::ptr::null_mut();
    let mut attributes: Option<IMFAttributes> = None;
    // SAFETY: the allocator is created through its interface id and set up before use.
    unsafe {
        MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut raw)
            .during("create the frame pool of the encoder")?;
        let allocator = IMFVideoSampleAllocatorEx::from_raw(raw);
        allocator
            .SetDirectXManager(&gpu.manager)
            .during("create the frame pool of the encoder")?;
        MFCreateAttributes(&mut attributes, 1).during("create the frame pool of the encoder")?;
        let attributes = attributes.ok_or_else(|| RecordError::Backend("no attributes".into()))?;
        let bind = D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0;
        attributes
            .SetUINT32(&MF_SA_D3D11_BINDFLAGS, bind as u32)
            .during("create the frame pool of the encoder")?;
        allocator
            .InitializeSampleAllocatorEx(2, POOL, &attributes, &media)
            .during("create the frame pool of the encoder")?;
        Ok(allocator)
    }
}

fn candidates() -> Result<Vec<IMFActivate>> {
    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_NV12,
    };
    let output = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };
    let (mut list, mut count) = (std::ptr::null_mut(), 0);
    // SAFETY: the returned array holds `count` references that are moved out before it is freed.
    unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input),
            Some(&output),
            &mut list,
            &mut count,
        )
        .during("look for a hardware encoder")?;
        if list.is_null() {
            return Ok(Vec::new());
        }
        let found = (0..count as usize)
            .filter_map(|i| std::ptr::read(list.add(i)))
            .collect();
        CoTaskMemFree(Some(list.cast()));
        Ok(found)
    }
}

fn friendly_name(activate: &IMFActivate) -> String {
    let (mut text, mut length) = (PWSTR::null(), 0);
    // SAFETY: the string is allocated by the call and freed here.
    unsafe {
        if activate
            .GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut text, &mut length)
            .is_err()
        {
            return "hardware H.264 encoder".into();
        }
        let name = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        name
    }
}
