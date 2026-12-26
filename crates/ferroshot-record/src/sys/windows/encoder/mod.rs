//! H.264 encoding: the hardware transform of the graphics card, else the software one.

mod frame;
mod hardware;
mod settings;
mod software;

pub(super) use frame::Input;
pub(super) use settings::Config;

use super::d3d::Gpu;
use crate::mp4::Packet;
use crate::{RecordError, Result};
use hardware::Hardware;
use software::Software;
use std::time::Duration;

pub(super) fn hardware_available() -> bool {
    hardware::available()
}

pub(super) enum Encoder {
    Hardware(Hardware),
    Software(Software),
}

impl Encoder {
    pub(super) fn new(gpu: &Gpu, config: Config) -> Result<Self> {
        match Hardware::new(gpu, config) {
            Ok(hardware) => Ok(Self::Hardware(hardware)),
            Err(_) => Software::new(gpu, config)
                .map(Self::Software)
                .map_err(|_| RecordError::NoEncoder),
        }
    }

    pub(super) fn is_hardware(&self) -> bool {
        matches!(self, Self::Hardware(_))
    }

    pub(super) fn name(&self) -> &str {
        match self {
            Self::Hardware(hardware) => &hardware.name,
            Self::Software(_) => "Microsoft H.264 software encoder",
        }
    }

    /// `None` while the encoder is busy.
    pub(super) fn acquire(&mut self, packets: &mut Vec<Packet>) -> Result<Option<Input>> {
        match self {
            Self::Hardware(hardware) => hardware.acquire(packets),
            Self::Software(software) => Ok(Some(software.acquire())),
        }
    }

    pub(super) fn submit(
        &mut self,
        input: Input,
        pts: Duration,
        packets: &mut Vec<Packet>,
    ) -> Result<()> {
        match self {
            Self::Hardware(hardware) => hardware.submit(input, pts, packets),
            Self::Software(software) => software.submit(pts, packets),
        }
    }

    /// Returns every frame still inside the encoder.
    pub(super) fn drain(&mut self, packets: &mut Vec<Packet>) -> Result<()> {
        match self {
            Self::Hardware(hardware) => hardware.drain(packets),
            Self::Software(software) => software.drain(packets),
        }
    }
}
