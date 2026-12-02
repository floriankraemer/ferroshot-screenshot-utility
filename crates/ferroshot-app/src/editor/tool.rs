#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Pen,
    Highlighter,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Text,
    Marker,
    Blur,
    Pixelate,
    Crop,
}

impl Tool {
    pub const ALL: [Tool; 12] = [
        Self::Select,
        Self::Pen,
        Self::Highlighter,
        Self::Line,
        Self::Arrow,
        Self::Rect,
        Self::Ellipse,
        Self::Text,
        Self::Marker,
        Self::Blur,
        Self::Pixelate,
        Self::Crop,
    ];

    /// Translation key of the tool name.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Select => "tool.select",
            Self::Pen => "tool.pen",
            Self::Highlighter => "tool.highlighter",
            Self::Line => "tool.line",
            Self::Arrow => "tool.arrow",
            Self::Rect => "tool.rect",
            Self::Ellipse => "tool.ellipse",
            Self::Text => "tool.text",
            Self::Marker => "tool.marker",
            Self::Blur => "tool.blur",
            Self::Pixelate => "tool.pixelate",
            Self::Crop => "tool.crop",
        }
    }
}

/// Look of the next shape. `fill` only applies to rectangles and ellipses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub color: [u8; 4],
    pub width: f32,
    pub fill: Option<[u8; 4]>,
    pub text_size: f32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            color: [230, 30, 30, 255],
            width: 4.0,
            fill: None,
            text_size: 24.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Language, find_in};

    #[test]
    fn every_tool_has_an_english_label() {
        for tool in Tool::ALL {
            assert!(
                find_in(Language::En, tool.label_key()).is_some(),
                "{tool:?}"
            );
        }
    }
}
