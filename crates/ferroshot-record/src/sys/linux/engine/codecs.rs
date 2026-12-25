//! Which encoders work on this machine, and the pipeline fragments around them.

use super::plugins;
use super::video::{self, Blend};
use crate::{RecordError, Result};
use gstreamer as gst;
use std::sync::OnceLock;

/// Bits per pixel and frame; screen content compresses well.
const BITS_PER_PIXEL: f64 = 0.1;
const MIN_KBIT: f64 = 2_000.0;
const KEYFRAME_SECONDS: u32 = 2;
const AAC_ENCODERS: [&str; 3] = ["avenc_aac", "fdkaacenc", "voaacenc"];
const AAC_BITRATE: &str = "192000";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoder {
    Va,
    VaLowPower,
    Nvidia,
    Vaapi,
    X264,
    OpenH264,
}

impl Encoder {
    /// Hardware first.
    const ALL: [Self; 6] = [
        Self::Va,
        Self::VaLowPower,
        Self::Nvidia,
        Self::Vaapi,
        Self::X264,
        Self::OpenH264,
    ];

    pub fn element(self) -> &'static str {
        match self {
            Self::Va => "vah264enc",
            Self::VaLowPower => "vah264lpenc",
            Self::Nvidia => "nvh264enc",
            Self::Vaapi => "vaapih264enc",
            Self::X264 => "x264enc",
            Self::OpenH264 => "openh264enc",
        }
    }

    pub fn is_hardware(self) -> bool {
        !matches!(self, Self::X264 | Self::OpenH264)
    }

    fn converter(self) -> &'static str {
        match self {
            Self::Va | Self::VaLowPower => "vapostproc",
            _ => "videoconvert",
        }
    }

    /// The settings that have to be made before the encoder starts.
    pub fn prepare(self, element: &gst::Element, fps: u32) {
        let gop = (fps * KEYFRAME_SECONDS).to_string();
        let set = |name: &str, value: &str| plugins::set_if_present(element, name, value);
        for name in ["key-int-max", "gop-size", "keyframe-period"] {
            set(name, &gop);
        }
        if self == Self::X264 {
            set("tune", "zerolatency");
            set("speed-preset", "veryfast");
        }
    }

    /// The bitrate follows the frame size, which is only known once data flows.
    pub fn set_bitrate(self, element: &gst::Element, width: u32, height: u32, fps: u32) {
        let pixels = f64::from(width) * f64::from(height) * f64::from(fps);
        let kbit = (pixels * BITS_PER_PIXEL / 1000.0).max(MIN_KBIT) as u32;
        // OpenH264 counts in bits.
        let value = match self {
            Self::OpenH264 => kbit * 1000,
            _ => kbit,
        };
        plugins::set_if_present(element, "bitrate", &value.to_string());
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Choice {
    pub encoder: Encoder,
    pub gpu_blend: bool,
}

/// The fragment from raw frames to the encoder's input. The element named `anchor` receives the
/// frames as they are stamped and decorated.
pub fn stage(blend: Blend, encoder: Encoder) -> String {
    let converter = encoder.converter();
    match blend {
        Blend::None => format!("identity name=anchor ! {converter}"),
        Blend::Cpu => {
            format!("videoconvert ! video/x-raw,format=BGR ! identity name=anchor ! {converter}")
        }
        Blend::Gpu => {
            // NVENC takes the GL texture directly.
            let out = match encoder {
                Encoder::Nvidia => String::new(),
                _ => format!(" ! gldownload ! {converter}"),
            };
            // Without the caps filter the compositor only forwards the composition when downstream
            // claims to understand it, and nothing gets drawn.
            format!("{GPU_BLEND} ! glcolorconvert{out}")
        }
    }
}

/// The output caps make the compositor draw rather than hand the composition downstream.
const GPU_BLEND: &str = "glupload ! glcolorconvert ! gloverlaycompositor name=anchor \
    ! video/x-raw(memory:GLMemory),format=RGBA";

/// Whether a sprite really shows up in the output of the GPU compositor. A pipeline that runs is
/// not enough: a wrong caps negotiation forwards the frames untouched.
fn blends_on_gpu() -> bool {
    let description = format!(
        "videotestsrc num-buffers=1 pattern=black ! video/x-raw,width=64,height=64 ! {GPU_BLEND} \
         ! gldownload ! videoconvert ! video/x-raw,format=GRAY8 ! appsink name=check"
    );
    plugins::exists("gloverlaycompositor") && video::draws_white_square(&description)
}

fn trial(blend: Blend, encoder: Encoder) -> bool {
    plugins::runs(&format!(
        "videotestsrc num-buffers=5 ! video/x-raw,width=640,height=368 ! {} ! {} ! fakesink",
        stage(blend, encoder),
        encoder.element()
    ))
}

fn probe() -> Option<Choice> {
    let encoder = Encoder::ALL
        .into_iter()
        .filter(|encoder| plugins::exists(encoder.element()))
        .find(|encoder| trial(Blend::None, *encoder))?;
    let gpu_blend = blends_on_gpu() && trial(Blend::Gpu, encoder);
    Some(Choice { encoder, gpu_blend })
}

/// Probed once per process.
pub fn video() -> Result<Choice> {
    static CHOICE: OnceLock<Option<Choice>> = OnceLock::new();
    plugins::init()?;
    plugins::require(&["videoconvert", "h264parse", "mp4mux"])?;
    CHOICE.get_or_init(probe).ok_or_else(|| {
        RecordError::Unsupported(
            "no H.264 encoder works; install gstreamer1.0-plugins-ugly (x264enc)".into(),
        )
    })
}

/// The fragment from raw audio to AAC.
pub fn aac() -> Result<String> {
    plugins::require(&["audioconvert", "audioresample", "aacparse"])?;
    let encoder = AAC_ENCODERS.into_iter().find(|name| plugins::exists(name));
    let Some(encoder) = encoder else {
        plugins::require(&AAC_ENCODERS[..1])?;
        return Err(plugins::backend("no AAC encoder"));
    };
    Ok(format!(
        "audioconvert ! audioresample ! {encoder} bitrate={AAC_BITRATE} ! aacparse"
    ))
}
