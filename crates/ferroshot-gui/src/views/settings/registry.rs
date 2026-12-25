//! Every option group; pages and search both derive from [`GROUPS`].

use super::group::Group;
use super::{appearance, audio, capture, general, recording, save, shortcuts};

pub const GROUPS: [&Group; 14] = [
    &general::LAUNCH,
    &general::AFTER,
    &save::OUTPUT,
    &save::FORMAT,
    &capture::TRIGGER,
    &capture::CONTENT,
    &recording::PREVIEW,
    &recording::VIDEO,
    &recording::CURSOR,
    &recording::KEYS,
    &audio::AUDIO,
    &shortcuts::GLOBAL,
    &shortcuts::WINDOW,
    &appearance::INTERFACE,
];
