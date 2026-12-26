use ferroshot_app::i18n::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    General,
    Save,
    Capture,
    Recording,
    Shortcuts,
    Appearance,
}

impl Tab {
    pub const ALL: [Tab; 6] = [
        Self::General,
        Self::Save,
        Self::Capture,
        Self::Recording,
        Self::Shortcuts,
        Self::Appearance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => t("settings.general"),
            Self::Save => t("cmd.save"),
            Self::Capture => t("settings.capture"),
            Self::Recording => t("record.title"),
            Self::Shortcuts => t("settings.shortcuts"),
            Self::Appearance => t("appearance.title"),
        }
    }
}
