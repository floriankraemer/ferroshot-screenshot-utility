//! Which sources go into which output track.

use ferroshot_core::settings::recording::{AudioSettings, TrackLayout};

/// Content of one output track. Devices are indices into [`AudioSettings::devices`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Track {
    /// All devices, plus the clicks unless they have their own track.
    Mixed,
    /// One device. With no separate click track the first device track also carries the clicks.
    Device(usize),
    Clicks,
}

pub(super) fn tracks(audio: &AudioSettings, click_sound: bool) -> Vec<Track> {
    let devices = audio.devices.len();
    let own_clicks = click_sound && audio.separate_click_track;
    let mut tracks: Vec<Track> = match audio.track_layout {
        TrackLayout::PerDevice => (0..devices).map(Track::Device).collect(),
        TrackLayout::Mixed if devices > 0 || (click_sound && !own_clicks) => vec![Track::Mixed],
        TrackLayout::Mixed => Vec::new(),
    };
    // Without any track to join, the clicks need their own.
    if own_clicks || (click_sound && tracks.is_empty()) {
        tracks.push(Track::Clicks);
    }
    tracks
}

impl Track {
    pub(super) fn has_device(self, device: usize) -> bool {
        match self {
            Self::Mixed => true,
            Self::Device(own) => own == device,
            Self::Clicks => false,
        }
    }

    pub(super) fn has_clicks(self, separate: bool) -> bool {
        match self {
            Self::Mixed | Self::Device(0) => !separate,
            Self::Device(_) => false,
            Self::Clicks => true,
        }
    }
}
