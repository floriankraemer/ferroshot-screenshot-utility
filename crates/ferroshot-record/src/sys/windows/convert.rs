//! Colour conversion between BGRA and NV12 with the D3D11 video processor, BT.709 with limited
//! range on the NV12 side.

use super::d3d::Gpu;
use super::fail::Context;
use crate::{RecordError, Result};
use std::mem::ManuallyDrop;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_TEX2D_ARRAY_VPOV, D3D11_TEX2D_VPIV, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
    D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0, D3D11_VIDEO_PROCESSOR_STREAM,
    D3D11_VIDEO_USAGE_PLAYBACK_NORMAL, D3D11_VPIV_DIMENSION_TEXTURE2D,
    D3D11_VPOV_DIMENSION_TEXTURE2DARRAY, ID3D11Texture2D, ID3D11VideoContext1, ID3D11VideoDevice,
    ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView,
    ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_TYPE,
    DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709, DXGI_RATIONAL,
};
use windows::core::Interface;

#[derive(Clone, Copy)]
pub(super) enum Direction {
    BgraToNv12,
    Nv12ToBgra,
}

impl Direction {
    fn colour_spaces(self) -> (DXGI_COLOR_SPACE_TYPE, DXGI_COLOR_SPACE_TYPE) {
        let rgb = DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709;
        let yuv = DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709;
        match self {
            Self::BgraToNv12 => (rgb, yuv),
            Self::Nv12ToBgra => (yuv, rgb),
        }
    }
}

pub(super) struct Converter {
    device: ID3D11VideoDevice,
    context: ID3D11VideoContext1,
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
}

impl Converter {
    /// Converts the top-left `width` x `height` pixels, unscaled.
    pub(super) fn new(gpu: &Gpu, width: u32, height: u32, direction: Direction) -> Result<Self> {
        let device: ID3D11VideoDevice = gpu.device.cast().during("use the video processor")?;
        let context: ID3D11VideoContext1 = gpu.context.cast().during("use the video processor")?;
        let rate = DXGI_RATIONAL {
            Numerator: 60,
            Denominator: 1,
        };
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: width,
            InputHeight: height,
            OutputFrameRate: rate,
            OutputWidth: width,
            OutputHeight: height,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        // SAFETY: `content` is fully initialised.
        let (enumerator, processor) = unsafe {
            let enumerator = device
                .CreateVideoProcessorEnumerator(&content)
                .during("use the video processor")?;
            let processor = device
                .CreateVideoProcessor(&enumerator, 0)
                .during("use the video processor")?;
            (enumerator, processor)
        };
        let (input, output) = direction.colour_spaces();
        let area = RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        // SAFETY: the processor belongs to this context's device.
        unsafe {
            context.VideoProcessorSetStreamColorSpace1(&processor, 0, input);
            context.VideoProcessorSetOutputColorSpace1(&processor, output);
            context.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&area));
            context.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&area));
        }
        Ok(Self {
            device,
            context,
            enumerator,
            processor,
        })
    }

    pub(super) fn convert(
        &self,
        source: (&ID3D11Texture2D, u32),
        target: (&ID3D11Texture2D, u32),
    ) -> Result<()> {
        let input = self.input_view(source.0, source.1)?;
        let output = self.output_view(target.0, target.1)?;
        let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(input)),
            ..D3D11_VIDEO_PROCESSOR_STREAM::default()
        }];
        // SAFETY: the views belong to this processor's enumerator.
        let converted = unsafe {
            self.context
                .VideoProcessorBlt(&self.processor, &output, 0, &streams)
        };
        // SAFETY: releases the reference that the stream description held.
        unsafe { ManuallyDrop::drop(&mut streams[0].pInputSurface) };
        converted.during("convert a frame")
    }

    fn input_view(
        &self,
        texture: &ID3D11Texture2D,
        slice: u32,
    ) -> Result<ID3D11VideoProcessorInputView> {
        let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV {
                    MipSlice: 0,
                    ArraySlice: slice,
                },
            },
        };
        let mut view = None;
        // SAFETY: `desc` matches a 2D texture.
        unsafe {
            self.device.CreateVideoProcessorInputView(
                texture,
                &self.enumerator,
                &desc,
                Some(&mut view),
            )
        }
        .during("convert a frame")?;
        view.ok_or_else(|| RecordError::Backend("no input view".into()))
    }

    fn output_view(
        &self,
        texture: &ID3D11Texture2D,
        slice: u32,
    ) -> Result<ID3D11VideoProcessorOutputView> {
        // The array form also covers a plain texture, as slice 0 of an array of one.
        let desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2DARRAY,
            Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                Texture2DArray: D3D11_TEX2D_ARRAY_VPOV {
                    MipSlice: 0,
                    FirstArraySlice: slice,
                    ArraySize: 1,
                },
            },
        };
        let mut view = None;
        // SAFETY: `desc` matches a render target texture.
        unsafe {
            self.device.CreateVideoProcessorOutputView(
                texture,
                &self.enumerator,
                &desc,
                Some(&mut view),
            )
        }
        .during("convert a frame")?;
        view.ok_or_else(|| RecordError::Backend("no output view".into()))
    }
}
