//! Windows Graphics Capture. Frames are polled, so none ever queue up: the frame pool holds two,
//! and only the newest one is used.

use super::d3d::Gpu;
use super::fail::Context;
use crate::Result;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::core::Interface;

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
const BUFFERS: i32 = 2;

pub(super) struct Capture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    device: IDirect3DDevice,
    size: SizeInt32,
}

/// One captured frame. Its buffer goes back to the pool when this is dropped.
pub(super) struct Frame {
    frame: Direct3D11CaptureFrame,
    pub texture: ID3D11Texture2D,
    pub width: u32,
    pub height: u32,
}

impl Drop for Frame {
    fn drop(&mut self) {
        let _ = self.frame.Close();
    }
}

impl Capture {
    pub(super) fn start(gpu: &Gpu, item: &GraphicsCaptureItem, pointer: bool) -> Result<Self> {
        let dxgi: IDXGIDevice = gpu.device.cast().during("share the device")?;
        // SAFETY: `dxgi` is the device behind `gpu`.
        let device: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
            .and_then(|device| device.cast())
            .during("share the device")?;
        let size = item.Size().during("read the capture size")?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, FORMAT, BUFFERS, size)
            .during("create the frame pool")?;
        let session = pool
            .CreateCaptureSession(item)
            .during("create the capture session")?;
        session
            .SetIsCursorCaptureEnabled(pointer)
            .during("set up the pointer capture")?;
        // Removes the yellow capture border; Windows 10 does not have this and keeps it.
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture().during("start the capture")?;
        Ok(Self {
            pool,
            session,
            device,
            size,
        })
    }

    pub(super) fn size(&self) -> (u32, u32) {
        (
            self.size.Width.max(0) as u32,
            self.size.Height.max(0) as u32,
        )
    }

    /// The newest frame, or `None` when the screen has not changed since the last call.
    pub(super) fn latest(&mut self) -> Result<Option<Frame>> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if let Some(older) = newest.replace(frame) {
                let _: windows::core::Result<()> = older.Close();
            }
        }
        newest.map(|frame| self.open(frame)).transpose()
    }

    fn open(&mut self, frame: Direct3D11CaptureFrame) -> Result<Frame> {
        let content = frame.ContentSize().during("read a frame")?;
        let access: IDirect3DDxgiInterfaceAccess = frame
            .Surface()
            .and_then(|surface| surface.cast())
            .during("read a frame")?;
        // SAFETY: the surface of a capture frame is a 2D texture.
        let texture = unsafe { access.GetInterface() }.during("read a frame")?;
        // A resized window: this frame is still in the old buffers, the next ones fit.
        let held = self.size;
        if content.Width != held.Width || content.Height != held.Height {
            self.pool
                .Recreate(&self.device, FORMAT, BUFFERS, content)
                .during("resize the capture")?;
            self.size = content;
        }
        Ok(Frame {
            frame,
            texture,
            width: content.Width.min(held.Width).max(1) as u32,
            height: content.Height.min(held.Height).max(1) as u32,
        })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
