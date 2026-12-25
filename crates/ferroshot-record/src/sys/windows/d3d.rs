//! The Direct3D device that capture, blending, conversion and encoding share, so that frames
//! never leave the GPU.

use super::fail::Context;
use crate::{RecordError, Result};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use windows::Win32::Media::MediaFoundation::{IMFDXGIDeviceManager, MFCreateDXGIDeviceManager};
use windows::core::Interface;

#[derive(Clone)]
pub(super) struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    /// Hands the device to Media Foundation transforms.
    pub manager: IMFDXGIDeviceManager,
}

impl Gpu {
    pub(super) fn new() -> Result<Self> {
        let (mut device, mut context) = (None, None);
        // SAFETY: the out pointers are valid for the duration of the call.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .during("create the Direct3D device")?;
        let (Some(device), Some(context)) = (device, context) else {
            return Err(RecordError::Backend("no Direct3D device".into()));
        };
        let manager = device_manager(&device)?;
        Ok(Self {
            device,
            context,
            manager,
        })
    }

    /// A texture that can be drawn to, drawn from and converted.
    pub(super) fn texture(
        &self,
        width: u32,
        height: u32,
        format: DXGI_FORMAT,
    ) -> Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: `desc` is fully initialised and `texture` receives the result.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }
            .during("create a texture")?;
        texture.ok_or_else(|| RecordError::Backend("no texture".into()))
    }
}

fn device_manager(device: &ID3D11Device) -> Result<IMFDXGIDeviceManager> {
    let multithread: ID3D11Multithread = device.cast().during("share the device")?;
    let (mut token, mut manager) = (0, None);
    // SAFETY: Media Foundation uses the device from its own threads, which this protects.
    unsafe {
        let _ = multithread.SetMultithreadProtected(true);
        MFCreateDXGIDeviceManager(&mut token, &mut manager).during("create the device manager")?;
    }
    let manager = manager.ok_or_else(|| RecordError::Backend("no device manager".into()))?;
    // SAFETY: `token` belongs to this manager.
    unsafe { manager.ResetDevice(device, token) }.during("share the device")?;
    Ok(manager)
}
