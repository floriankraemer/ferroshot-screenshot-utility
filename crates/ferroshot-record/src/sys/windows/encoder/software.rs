//! The software encoder of Windows. Frames go through system memory.

use super::super::d3d::Gpu;
use super::super::fail::Context;
use super::super::mft::{self, Output};
use super::frame::{self, Input};
use super::settings::{self, Config, Keyframes};
use crate::mp4::Packet;
use crate::{RecordError, Result};
use std::time::Duration;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_STAGING, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
use windows::Win32::Media::MediaFoundation::{
    CMSH264EncoderMFT, IMFSample, IMFTransform, MFT_MESSAGE_COMMAND_DRAIN,
    MFT_MESSAGE_NOTIFY_END_OF_STREAM,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};

pub(crate) struct Software {
    gpu: Gpu,
    transform: IMFTransform,
    config: Config,
    keyframes: Keyframes,
    texture: ID3D11Texture2D,
    staging: ID3D11Texture2D,
}

impl Software {
    pub(super) fn new(gpu: &Gpu, config: Config) -> Result<Self> {
        // SAFETY: the class is the in-process H.264 encoder.
        let transform: IMFTransform =
            unsafe { CoCreateInstance(&CMSH264EncoderMFT, None, CLSCTX_INPROC_SERVER) }
                .during("start the software encoder")?;
        settings::configure(&transform, config)?;
        let texture = gpu.texture(config.width, config.height, DXGI_FORMAT_NV12)?;
        let staging = staging_copy(gpu, &texture)?;
        Ok(Self {
            gpu: gpu.clone(),
            transform,
            config,
            keyframes: Keyframes::default(),
            texture,
            staging,
        })
    }

    pub(super) fn acquire(&self) -> Input {
        Input {
            texture: self.texture.clone(),
            slice: 0,
            sample: None,
        }
    }

    pub(super) fn submit(&mut self, pts: Duration, packets: &mut Vec<Packet>) -> Result<()> {
        let sample = self.read_back()?;
        self.keyframes.request(&self.transform, pts);
        // SAFETY: the sample holds one complete NV12 frame.
        unsafe {
            sample.SetSampleTime(mft::ticks(pts)).during("encode")?;
            sample
                .SetSampleDuration(10_000_000 / i64::from(self.config.fps))
                .during("encode")?;
            self.transform
                .ProcessInput(0, &sample, 0)
                .during("encode")?;
        }
        self.collect(packets)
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
        self.collect(packets)
    }

    fn collect(&mut self, packets: &mut Vec<Packet>) -> Result<()> {
        loop {
            match mft::pull(&self.transform)? {
                Output::Sample(sample) => packets.push(frame::packet(&self.transform, &sample)?),
                Output::NeedsInput => return Ok(()),
                Output::FormatChanged => {
                    return Err(RecordError::Backend(
                        "the encoder changed its format".into(),
                    ));
                }
            }
        }
    }

    /// Copies the frame to system memory, without the row padding of the texture.
    fn read_back(&self) -> Result<IMFSample> {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the staging texture is CPU readable and unmapped below.
        unsafe {
            self.gpu.context.CopyResource(&self.staging, &self.texture);
            self.gpu
                .context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .during("read a frame back")?;
        }
        let (width, height) = (self.config.width as usize, self.config.height as usize);
        // The chroma plane follows the luma plane at the same pitch, with half as many rows.
        let rows = height + height / 2;
        let sample = mft::memory_sample(width * rows, |out| {
            for (row, line) in out.chunks_exact_mut(width).enumerate() {
                // SAFETY: the mapping holds `rows` rows of `RowPitch` bytes.
                let source = unsafe {
                    std::slice::from_raw_parts(
                        mapped
                            .pData
                            .cast::<u8>()
                            .add(row * mapped.RowPitch as usize),
                        width,
                    )
                };
                line.copy_from_slice(source);
            }
        });
        // SAFETY: mapped above.
        unsafe { self.gpu.context.Unmap(&self.staging, 0) };
        sample
    }
}

fn staging_copy(gpu: &Gpu, texture: &ID3D11Texture2D) -> Result<ID3D11Texture2D> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    let mut staging = None;
    // SAFETY: `desc` is filled before it is changed and used.
    unsafe {
        texture.GetDesc(&mut desc);
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        gpu.device
            .CreateTexture2D(&desc, None, Some(&mut staging))
            .during("create a texture")?;
    }
    staging.ok_or_else(|| RecordError::Backend("no texture".into()))
}
