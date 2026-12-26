//! An option group: the unit the settings pages and the search are built from.

use super::tab::Tab;
use crate::action::Action;
use crate::views::effects_preview::EffectsPreview;
use egui::Ui;
use ferroshot_app::i18n::t;
use ferroshot_core::settings::Settings;
use ferroshot_record::{AudioDevice, Capabilities};
use std::collections::BTreeMap;
use std::sync::Arc;

/// What the user typed for each command, valid or not.
pub type Typed = BTreeMap<&'static str, String>;

/// What the recorder reports about this system; `None` while it is still asking.
#[derive(Clone, Debug, Default)]
pub struct RecordingInfo {
    pub capabilities: Option<Capabilities>,
    pub devices: Option<Arc<[AudioDevice]>>,
}

/// What a group draws into: the draft and the things its rows may raise or need.
pub struct Form<'a> {
    pub settings: &'a mut Settings,
    pub typed: &'a mut Typed,
    pub actions: &'a mut Vec<Action>,
    pub global_hotkeys: bool,
    pub recording: &'a RecordingInfo,
    pub preview: &'a mut EffectsPreview,
}

pub struct Group {
    pub tab: Tab,
    /// Catalog key of the group box title.
    pub title: &'static str,
    /// Catalog keys of the texts search looks at besides the title.
    pub terms: fn() -> Vec<&'static str>,
    pub show: fn(&mut Ui, &mut Form),
}

impl Group {
    /// Whether the lowercase `query` is part of the group title, its tab or one of its rows.
    pub fn matches(&self, query: &str) -> bool {
        let has = |text: &str| text.to_lowercase().contains(query);
        has(t(self.title)) || has(self.tab.label()) || (self.terms)().into_iter().any(|k| has(t(k)))
    }
}
