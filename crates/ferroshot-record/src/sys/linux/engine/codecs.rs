//! Which encoders work on this machine, and the pipeline fragments around them.

use super::plugins;
use super::video::{self, Blend};
use crate::{RecordError, Result};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_video::UpstreamForceKeyUnitEvent;
use std::sync::OnceLock;
use std::time::Duration;

/// Bits per pixel and frame; screen content compresses well.
const BITS_PER_PIXEL: f64 = 0.1;
const MIN_KBIT: f64 = 2_000.0;
const KEYFRAME_SECONDS: u32 = 2;
const KEYFRAME_INTERVAL: Duration = Duration::from_secs(KEYFRAME_SECONDS as u64);
/// With the priming of each: how many frames of silence it puts in front of the audio. Measured for
/// the first and the last with a sweep; the second as its documentation gives it.
const AAC_ENCODERS: [(&str, u64); 3] =
    [("avenc_aac", 1024), ("fdkaacenc", 2048), ("voaacenc", 1600)];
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
            // Left to itself the conversion keeps the full colour resolution, which few players
            // decode. The MP4 header declares BT.709.
            _ => "videoconvert ! video/x-raw,format={NV12,I420},colorimetry=bt709",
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
        if self == Self::Vaapi {
            // Its default is a constant quality that ignores the bitrate.
            plugins::set_choice(element, "rate-control", "vbr");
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

/// Asks for keyframes by time. The encoders count frames, and a still screen has few of them.
pub struct Keyframes {
    encoder: gst::Element,
    last: Duration,
}

impl Keyframes {
    pub fn new(encoder: gst::Element) -> Self {
        Self {
            encoder,
            last: Duration::ZERO,
        }
    }

    /// To be called with the time of each frame.
    pub fn request(&mut self, at: Duration) {
        if at < self.last + KEYFRAME_INTERVAL {
            return;
        }
        self.last = at;
        if let Some(output) = self.encoder.static_pad("src") {
            // An encoder that refuses still follows its own interval.
            output.send_event(
                UpstreamForceKeyUnitEvent::builder()
                    .all_headers(true)
                    .build(),
            );
        }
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
                Encoder::Nvidia => {
                    " ! video/x-raw(memory:GLMemory),format=NV12,colorimetry=bt709".into()
                }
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
    plugins::require(&["videoconvert", "h264parse", "appsink"])?;
    CHOICE.get_or_init(probe).ok_or_else(|| {
        // The software encoder is the one a user can install.
        match plugins::require(&["x264enc"]) {
            Err(missing) => missing,
            Ok(()) => RecordError::NoEncoder,
        }
    })
}

pub struct Aac {
    /// The fragment from raw audio to AAC.
    pub description: String,
    /// Frames of silence the encoder adds at the start.
    pub priming: u64,
}

pub fn aac() -> Result<Aac> {
    plugins::require(&["audioconvert", "audioresample", "aacparse"])?;
    let encoder = AAC_ENCODERS
        .into_iter()
        .find(|(name, _)| plugins::exists(name));
    let Some((encoder, priming)) = encoder else {
        plugins::require(&[AAC_ENCODERS[0].0])?;
        return Err(plugins::backend("no AAC encoder"));
    };
    Ok(Aac {
        description: format!("audioconvert ! audioresample ! {encoder} bitrate={AAC_BITRATE}"),
        priming,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gstreamer_app::AppSink;

    /// Where the second click of a metronome is, in frames.
    fn second_tick(codec: &str) -> usize {
        let pipeline = plugins::parse(&format!(
            "audiotestsrc wave=ticks num-buffers=80 samplesperbuffer=1024 \
             ! audio/x-raw,rate=48000,channels=2 ! {codec} ! audioconvert \
             ! audio/x-raw,format=F32LE,channels=1,layout=interleaved ! appsink name=out sync=false"
        ))
        .unwrap();
        let sink = plugins::element(&pipeline, "out").unwrap();
        let sink = sink.downcast::<AppSink>().unwrap();
        pipeline.set_state(gst::State::Playing).unwrap();
        let mut samples: Vec<f32> = Vec::new();
        while let Ok(sample) = sink.pull_sample() {
            let data = sample.buffer().unwrap().map_readable().unwrap();
            let words = data.as_chunks::<4>().0;
            samples.extend(words.iter().map(|b| f32::from_le_bytes(*b)));
        }
        pipeline.set_state(gst::State::Null).unwrap();
        let from = 24_000;
        from + samples[from..].iter().position(|s| s.abs() > 0.2).unwrap()
    }

    #[test]
    fn the_priming_of_the_aac_encoder_is_known() {
        plugins::init().unwrap();
        let Ok(aac) = aac() else {
            return;
        };
        let codec = format!("{} ! aacparse ! avdec_aac", aac.description);
        let delay = second_tick(&codec).abs_diff(second_tick("identity")) as u64;
        assert!(delay.abs_diff(aac.priming) < 100, "{delay}");
    }
}
