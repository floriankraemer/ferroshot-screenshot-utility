//! The `ftyp` and `moov` boxes that describe the tracks. Samples follow in fragments.

use super::config::{AudioConfig, VIDEO_TIMESCALE, VideoConfig};
use mp4_atom::esds::{DecoderConfig, DecoderSpecific, EsDescriptor, SLConfig};
use mp4_atom::{
    Audio, Avc1, Avcc, Codec, Colr, Dinf, Dref, Encode, Esds, FixedPoint, FourCC, Ftyp, Hdlr, Mdhd,
    Mdia, Mehd, Minf, Moov, Mp4a, Mvex, Mvhd, Smhd, Stbl, Stsd, Tkhd, Trak, Trex, Url, Visual,
    Vmhd,
};

/// Unit of the durations that concern the whole file.
pub(super) const MOVIE_TIMESCALE: u32 = 1000;
const AAC_LC: u8 = 2;
const AAC_FREQUENCIES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];

pub(super) fn header(
    video: &VideoConfig,
    audio: &[AudioConfig],
    avcc: Avcc,
) -> mp4_atom::Result<Vec<u8>> {
    let mut out = Vec::new();
    ftyp().encode(&mut out)?;
    let mut tracks = vec![video_track(video, avcc)];
    let audio_tracks = audio.iter().enumerate();
    tracks.extend(audio_tracks.map(|(index, config)| audio_track(index, config)));
    moov(tracks).encode(&mut out)?;
    Ok(out)
}

/// Where the encoded header holds the total duration as 8 bytes, behind the name, the version and the
/// flags of its box.
pub(super) fn duration_offset(header: &[u8]) -> usize {
    let name = header.windows(4).position(|name| name == b"mehd");
    name.unwrap_or(0) + 8
}

fn ftyp() -> Ftyp {
    Ftyp {
        major_brand: FourCC::new(b"isom"),
        minor_version: 0x200,
        compatible_brands: [b"isom", b"iso6", b"avc1", b"mp41"]
            .map(FourCC::new)
            .to_vec(),
    }
}

fn moov(trak: Vec<Trak>) -> Moov {
    let trex = trak.iter().map(|t| Trex {
        track_id: t.tkhd.track_id,
        default_sample_description_index: 1,
        ..Trex::default()
    });
    Moov {
        mvhd: Mvhd {
            timescale: MOVIE_TIMESCALE,
            rate: FixedPoint::new(1, 0),
            volume: FixedPoint::new(1, 0),
            next_track_id: trak.len() as u32 + 1,
            ..Mvhd::default()
        },
        mvex: Some(Mvex {
            // Players would call the length of the file unknown without it.
            mehd: Some(Mehd::default()),
            trex: trex.collect(),
        }),
        trak,
        ..Moov::default()
    }
}

fn video_track(video: &VideoConfig, avcc: Avcc) -> Trak {
    let codec = Codec::Avc1(Avc1 {
        visual: Visual {
            data_reference_index: 1,
            width: video.width as u16,
            height: video.height as u16,
            ..Visual::default()
        },
        avcc,
        // BT.709, limited range: what the colour conversion of the backend produces.
        colr: vec![Colr::Nclx {
            colour_primaries: 1,
            transfer_characteristics: 1,
            matrix_coefficients: 1,
            full_range_flag: false,
        }],
        btrt: None,
        pasp: None,
        taic: None,
        fiel: None,
        spatial: None,
    });
    let tkhd = Tkhd {
        width: (video.width as u16).into(),
        height: (video.height as u16).into(),
        ..track_header(1)
    };
    let minf = Minf {
        vmhd: Some(Vmhd::default()),
        ..media_info(codec)
    };
    track(tkhd, VIDEO_TIMESCALE, b"vide", "Video", minf)
}

fn audio_track(index: usize, audio: &AudioConfig) -> Trak {
    let codec = Codec::Mp4a(Mp4a {
        audio: Audio {
            data_reference_index: 1,
            channel_count: audio.channels,
            sample_size: 16,
            sample_rate: (audio.sample_rate as u16).into(),
        },
        esds: esds(audio),
        btrt: None,
        taic: None,
    });
    let tkhd = Tkhd {
        // Players pick one track of the group; the first one is the default.
        alternate_group: 1,
        enabled: index == 0,
        volume: FixedPoint::new(1, 0),
        ..track_header(index as u32 + 2)
    };
    let minf = Minf {
        smhd: Some(Smhd::default()),
        ..media_info(codec)
    };
    track(tkhd, audio.sample_rate, b"soun", &audio.name, minf)
}

fn esds(audio: &AudioConfig) -> Esds {
    let frequency = AAC_FREQUENCIES.iter().position(|&f| f == audio.sample_rate);
    Esds {
        es_desc: EsDescriptor {
            dec_config: DecoderConfig {
                // MPEG-4 audio.
                object_type_indication: 0x40,
                stream_type: 5,
                dec_specific: Some(DecoderSpecific {
                    profile: AAC_LC,
                    freq_index: frequency.unwrap_or(3) as u8,
                    chan_conf: audio.channels as u8,
                    raw: Vec::new(),
                }),
                ..DecoderConfig::default()
            },
            sl_config: SLConfig::default(),
            ..EsDescriptor::default()
        },
    }
}

fn track_header(track_id: u32) -> Tkhd {
    Tkhd {
        track_id,
        enabled: true,
        in_movie: true,
        ..Tkhd::default()
    }
}

fn media_info(codec: Codec) -> Minf {
    Minf {
        dinf: Dinf {
            dref: Dref {
                entries: vec![Url::default().into()],
            },
        },
        stbl: Stbl {
            stsd: Stsd {
                codecs: vec![codec],
            },
            stco: Some(Default::default()),
            ..Stbl::default()
        },
        ..Minf::default()
    }
}

fn track(tkhd: Tkhd, timescale: u32, handler: &[u8; 4], name: &str, minf: Minf) -> Trak {
    Trak {
        tkhd,
        mdia: Mdia {
            mdhd: Mdhd {
                timescale,
                language: "und".into(),
                ..Mdhd::default()
            },
            hdlr: Hdlr {
                handler: FourCC::new(handler),
                name: name.into(),
            },
            minf,
            ..Mdia::default()
        },
        ..Trak::default()
    }
}
