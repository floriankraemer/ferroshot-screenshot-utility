//! Icons of the whole app. The Material icon theme holds file type icons only, so actions and tools use
//! Lucide (vendored in `third_party/lucide`). Each is rasterised once per size, white, and tinted with the
//! text color when drawn, so it follows the theme and stays sharp at any scale.

use egui::load::SizedTexture;
use egui::{
    Button, Color32, ColorImage, Context, Id, Image, Response, RichText, Role, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, WidgetInfo, vec2,
};
use ferroshot_app::editor::Tool;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const ICON_PT: f32 = 16.0;
const TOOL_ICON_PT: f32 = 20.0;
const TOOL_BUTTON_PT: f32 = 32.0;
const PRIMARY_HEIGHT: f32 = 36.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Camera,
    Save,
    SaveAs,
    Copy,
    CopyPath,
    OpenFolder,
    OpenWith,
    Settings,
    Discard,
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
    Undo,
    Redo,
    Fit,
    ZoomIn,
    ZoomOut,
    Apply,
    Cancel,
    Revert,
    Record,
    Stop,
    Refresh,
}

impl Icon {
    pub fn of(tool: Tool) -> Self {
        match tool {
            Tool::Select => Self::Select,
            Tool::Pen => Self::Pen,
            Tool::Highlighter => Self::Highlighter,
            Tool::Line => Self::Line,
            Tool::Arrow => Self::Arrow,
            Tool::Rect => Self::Rect,
            Tool::Ellipse => Self::Ellipse,
            Tool::Text => Self::Text,
            Tool::Marker => Self::Marker,
            Tool::Blur => Self::Blur,
            Tool::Pixelate => Self::Pixelate,
            Tool::Crop => Self::Crop,
        }
    }

    #[cfg(test)]
    const ALL: [Icon; 32] = [
        Self::Camera,
        Self::Save,
        Self::SaveAs,
        Self::Copy,
        Self::CopyPath,
        Self::OpenFolder,
        Self::OpenWith,
        Self::Settings,
        Self::Discard,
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
        Self::Undo,
        Self::Redo,
        Self::Fit,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::Apply,
        Self::Cancel,
        Self::Revert,
        Self::Record,
        Self::Stop,
        Self::Refresh,
    ];

    fn svg(self) -> &'static str {
        macro_rules! lucide {
            ($name:literal) => {
                include_str!(concat!("../../../third_party/lucide/", $name, ".svg"))
            };
        }
        match self {
            Self::Camera => lucide!("camera"),
            Self::Save => lucide!("save"),
            Self::SaveAs => lucide!("file-down"),
            Self::Copy => lucide!("copy"),
            Self::CopyPath => lucide!("link"),
            Self::OpenFolder => lucide!("folder-open"),
            Self::OpenWith => lucide!("external-link"),
            Self::Settings => lucide!("settings"),
            Self::Discard => lucide!("trash"),
            Self::Select => lucide!("mouse-pointer-2"),
            Self::Pen => lucide!("pencil"),
            Self::Highlighter => lucide!("highlighter"),
            Self::Line => lucide!("minus"),
            Self::Arrow => lucide!("arrow-up-right"),
            Self::Rect => lucide!("square"),
            Self::Ellipse => lucide!("circle"),
            Self::Text => lucide!("type"),
            Self::Marker => lucide!("hash"),
            Self::Blur => lucide!("droplet"),
            Self::Pixelate => lucide!("grid-3x3"),
            Self::Crop => lucide!("crop"),
            Self::Undo => lucide!("undo-2"),
            Self::Redo => lucide!("redo-2"),
            Self::Fit => lucide!("maximize"),
            Self::ZoomIn => lucide!("zoom-in"),
            Self::ZoomOut => lucide!("zoom-out"),
            Self::Apply => lucide!("check"),
            Self::Cancel => lucide!("x"),
            Self::Revert => lucide!("rotate-ccw"),
            Self::Record => lucide!("circle"),
            Self::Stop => lucide!("square"),
            Self::Refresh => lucide!("refresh-cw"),
        }
    }
}

/// A button with the icon in front of the label, tinted like the label.
pub fn button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let widget = button_widget(ui, icon, label);
    ui.add(widget)
}

/// The same button, not yet added, for `add_enabled`.
pub fn button_widget(ui: &Ui, icon: Icon, label: &str) -> Button<'static> {
    let image = tinted(ui, icon, ICON_PT);
    Button::image_and_text(image, label.to_owned())
}

/// The one call to action of a window: bigger, strong label, accent outline.
pub fn primary_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let image = tinted(ui, icon, ICON_PT);
    let outline = Stroke::new(1.5, ui.visuals().selection.bg_fill);
    let button = Button::image_and_text(image, RichText::new(label).strong())
        .min_size(vec2(0.0, PRIMARY_HEIGHT))
        .stroke(outline);
    ui.add(button)
}

/// A square toggle button with only the icon. `label` names it for screen readers and the tooltip.
pub fn tool_button(ui: &mut Ui, icon: Icon, selected: bool, label: &str) -> Response {
    let size = vec2(TOOL_BUTTON_PT, TOOL_BUTTON_PT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, label));
    let visuals = ui.style().interact_selectable(&response, selected);
    let frame = (
        visuals.corner_radius,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
    );
    ui.painter()
        .rect(rect, frame.0, frame.1, frame.2, StrokeKind::Inside);
    let area = egui::Rect::from_center_size(rect.center(), vec2(TOOL_ICON_PT, TOOL_ICON_PT));
    image(ui.ctx(), icon, TOOL_ICON_PT)
        .tint(visuals.fg_stroke.color)
        .paint_at(ui, area);
    response.on_hover_text(label)
}

fn tinted(ui: &Ui, icon: Icon, size_pt: f32) -> Image<'static> {
    image(ui.ctx(), icon, size_pt).tint(ui.visuals().text_color())
}

/// The icon `size_pt` points wide, sharp at the current pixel density.
pub fn image(ctx: &Context, icon: Icon, size_pt: f32) -> Image<'static> {
    let px = (size_pt * ctx.pixels_per_point()).round().max(1.0) as u32;
    let id = textures(ctx).get(ctx, icon, px);
    Image::from_texture(SizedTexture::new(id, vec2(size_pt, size_pt)))
}

/// The rasterised icons live in the egui context, so every view shares one set.
#[derive(Clone, Default)]
struct Textures(Arc<Mutex<HashMap<(Icon, u32), TextureHandle>>>);

fn textures(ctx: &Context) -> Textures {
    let key = Id::unique("ferroshot-gui-icon-textures");
    ctx.data_mut(|data| {
        data.get_temp_mut_or_insert_with(key, Textures::default)
            .clone()
    })
}

impl Textures {
    fn get(&self, ctx: &Context, icon: Icon, px: u32) -> egui::TextureId {
        let mut cache = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache
            .entry((icon, px))
            .or_insert_with(|| load(ctx, icon, px))
            .id()
    }
}

fn load(ctx: &Context, icon: Icon, px: u32) -> TextureHandle {
    let size = format!("\"{px}\"");
    let svg = icon
        .svg()
        .replace("currentColor", "#fff")
        .replace("width=\"24\"", &format!("width={size}"))
        .replace("height=\"24\"", &format!("height={size}"));
    let image = match icon_theme::rasterise_svg(svg.as_bytes()) {
        Ok(icon) => ColorImage::from_rgba_premultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.pixels,
        ),
        Err(err) => {
            log::warn!("icon {icon:?} cannot be rendered: {err}");
            ColorImage::filled([1, 1], Color32::TRANSPARENT)
        }
    };
    ctx.load_texture(format!("icon:{icon:?}:{px}"), image, TextureOptions::LINEAR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_icon_rasterises_to_visible_pixels() {
        for icon in Icon::ALL {
            let svg = icon.svg().replace("currentColor", "#fff");
            let rendered = icon_theme::rasterise_svg(svg.as_bytes()).unwrap();
            assert!(rendered.pixels.iter().any(|byte| *byte != 0), "{icon:?}");
        }
    }

    #[test]
    fn every_tool_has_its_own_icon() {
        let icons: HashSet<_> = Tool::ALL.into_iter().map(Icon::of).collect();
        assert_eq!(icons.len(), Tool::ALL.len());
    }

    #[test]
    fn every_icon_is_listed_once() {
        let listed: HashSet<_> = Icon::ALL.into_iter().collect();
        assert_eq!(listed.len(), Icon::ALL.len());
    }

    #[test]
    fn an_icon_is_rasterised_once_per_size() {
        let ctx = Context::default();
        let cache = textures(&ctx);
        let first = cache.get(&ctx, Icon::Pen, 20);
        assert_eq!(textures(&ctx).get(&ctx, Icon::Pen, 20), first);
        assert_ne!(cache.get(&ctx, Icon::Pen, 40), first);
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
    }
}
