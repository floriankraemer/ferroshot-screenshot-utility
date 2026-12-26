//! The audio endpoints: inputs are microphones, outputs are recorded as system audio.

use super::super::fail::Context;
use crate::{AudioDevice, AudioKind, Result};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, EDataFlow, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
    eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::core::{HSTRING, PWSTR};

pub(super) fn enumerator() -> Result<IMMDeviceEnumerator> {
    // SAFETY: the class is the system device enumerator.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
        .during("list the audio devices")
}

pub(super) fn by_id(id: &str) -> Result<IMMDevice> {
    // SAFETY: the string outlives the call.
    unsafe { enumerator()?.GetDevice(&HSTRING::from(id)) }.during("open the audio device")
}

/// Needs COM on the calling thread.
pub(crate) fn list() -> Result<Vec<AudioDevice>> {
    let enumerator = enumerator()?;
    let mut devices = of_flow(&enumerator, eCapture, AudioKind::Microphone)?;
    devices.extend(of_flow(&enumerator, eRender, AudioKind::System)?);
    Ok(devices)
}

fn of_flow(
    enumerator: &IMMDeviceEnumerator,
    flow: EDataFlow,
    kind: AudioKind,
) -> Result<Vec<AudioDevice>> {
    // SAFETY: indices stay below the count of the collection.
    unsafe {
        let all = enumerator
            .EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)
            .during("list the audio devices")?;
        let count = all.GetCount().during("list the audio devices")?;
        // One endpoint that vanishes or cannot be read must not hide the others.
        let found = (0..count)
            .filter_map(|i| describe(&all.Item(i).ok()?, kind).ok())
            .collect();
        Ok(found)
    }
}

fn describe(device: &IMMDevice, kind: AudioKind) -> Result<AudioDevice> {
    // SAFETY: the id string is allocated by the call and freed here.
    unsafe {
        let text: PWSTR = device.GetId().during("list the audio devices")?;
        let id = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        let name = device
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
            .map(|value| value.to_string())
            .during("read the device name")?;
        Ok(AudioDevice { id, name, kind })
    }
}
