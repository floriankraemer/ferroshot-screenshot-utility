//! speccraft-gui: egui presentation layer over `sc-app`. Renders state and forwards input; holds no logic.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod action;
mod app;
mod command;
mod theme;
mod views;

use sc_core::settings::Settings;

fn main() -> eframe::Result {
    log::info!(
        "speccraft {} ({}, built {}) on {} {}",
        env!("CARGO_PKG_VERSION"),
        env!("SC_GIT_HASH"),
        env!("SC_BUILD_DATE"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_title(app::window_title())
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png"))
                    .expect("embedded app icon is a valid PNG"),
            ),
        ..Default::default()
    };
    eframe::run_native(
        app::window_title(),
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, Settings::default())))),
    )
}
