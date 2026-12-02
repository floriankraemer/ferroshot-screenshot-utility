//! Button icons. The Material icon theme holds file type icons only, so actions use Lucide (vendored in
//! `third_party/lucide`). Each is rasterised once per size, white, and tinted with the text color when drawn.

use egui::load::SizedTexture;
use egui::{
    Button, Color32, ColorImage, Context, Image, Response, RichText, Stroke, TextureHandle,
    TextureOptions, Ui, vec2,
};
use std::collections::HashMap;

pub const ICON_PT: f32 = 16.0;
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
}

impl Icon {
    #[cfg(test)]
    const ALL: [Icon; 9] = [
        Self::Camera,
        Self::Save,
        Self::SaveAs,
        Self::Copy,
        Self::CopyPath,
        Self::OpenFolder,
        Self::OpenWith,
        Self::Settings,
        Self::Discard,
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
        }
    }
}

#[derive(Default)]
pub struct Icons {
    textures: HashMap<(Icon, u32), TextureHandle>,
}

impl Icons {
    /// A button with the icon in front of the label, tinted like the label.
    pub fn button(&mut self, ui: &mut Ui, icon: Icon, label: &str) -> Response {
        let tint = ui.visuals().text_color();
        let image = self.image(ui.ctx(), icon).tint(tint);
        ui.add(Button::image_and_text(image, label))
    }

    /// The one call to action of a window: bigger, strong label, accent outline.
    pub fn primary_button(&mut self, ui: &mut Ui, icon: Icon, label: &str) -> Response {
        let tint = ui.visuals().text_color();
        let image = self.image(ui.ctx(), icon).tint(tint);
        let outline = Stroke::new(1.5, ui.visuals().selection.bg_fill);
        let button = Button::image_and_text(image, RichText::new(label).strong())
            .min_size(vec2(0.0, PRIMARY_HEIGHT))
            .stroke(outline);
        ui.add(button)
    }

    /// The icon `ICON_PT` points wide, sharp at the current pixel density.
    fn image(&mut self, ctx: &Context, icon: Icon) -> Image<'static> {
        let px = (ICON_PT * ctx.pixels_per_point()).round().max(1.0) as u32;
        let texture = self
            .textures
            .entry((icon, px))
            .or_insert_with(|| load(ctx, icon, px));
        Image::from_texture(SizedTexture::new(texture.id(), vec2(ICON_PT, ICON_PT)))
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

    #[test]
    fn every_icon_rasterises_to_visible_pixels() {
        for icon in Icon::ALL {
            let svg = icon.svg().replace("currentColor", "#fff");
            let rendered = icon_theme::rasterise_svg(svg.as_bytes()).unwrap();
            assert!(rendered.pixels.iter().any(|byte| *byte != 0), "{icon:?}");
        }
    }
}
