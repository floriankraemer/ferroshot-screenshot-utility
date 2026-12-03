//! Every option group; pages and search both derive from [`GROUPS`].

use super::group::Group;
use super::{appearance, capture, general, save, shortcuts};

pub const GROUPS: [&Group; 9] = [
    &general::LAUNCH,
    &general::AFTER,
    &save::OUTPUT,
    &save::FORMAT,
    &capture::TRIGGER,
    &capture::CONTENT,
    &shortcuts::GLOBAL,
    &shortcuts::WINDOW,
    &appearance::INTERFACE,
];
