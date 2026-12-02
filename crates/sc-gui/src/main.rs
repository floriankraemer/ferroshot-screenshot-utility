//! speccraft-gui: egui presentation layer over `sc-app`. Renders state and forwards input; holds no logic.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod action;
mod app;
mod command;
mod fonts;
mod icons;
mod system;
mod theme;
mod views;

use app::{App, Config};
use sc_app::Session;
use sc_app::clock::{LocalWallClock, SystemClock};
use sc_app::instance::{Instance, PrimaryInstance, acquire};
use sc_app::launch::Launch;
use sc_app::output::{Output, SystemLauncher};
use sc_app::session::CaptureRequest;
use sc_app::workflow::Workflow;
use sc_core::capture::default_backend;
use sc_core::settings::{OnLaunch, Settings, config_path};
use std::sync::Arc;
use system::clipboard::SystemClipboard;

/// What the first thing to capture is: the command line wins over the launch setting.
fn first_capture(launch: &Launch, settings: &Settings) -> Option<CaptureRequest> {
    launch.request(settings).or_else(|| {
        let wanted = settings.on_launch == OnLaunch::TakeScreenshot;
        wanted.then(|| CaptureRequest::new(settings.default_mode))
    })
}

/// `Ok(None)` when the lock cannot be taken for another reason than a running instance; the app starts anyway.
fn claim_instance(args: &[String]) -> Result<Option<PrimaryInstance>, ()> {
    let Some(dir) = config_path().and_then(|path| path.parent().map(ToOwned::to_owned)) else {
        return Ok(None);
    };
    match acquire(&dir, args) {
        Ok(Instance::Primary(primary)) => Ok(Some(primary)),
        Ok(Instance::Existing { .. }) => Err(()),
        Err(err) => {
            log::warn!("single instance guard unavailable: {err}");
            Ok(None)
        }
    }
}

fn workflow(settings: Settings) -> Workflow {
    let output = Output::new(
        Box::new(SystemClipboard::default()),
        Box::new(SystemLauncher),
        Box::new(LocalWallClock),
    );
    let session = Session::new(default_backend(), settings);
    Workflow::new(session, output, Arc::new(SystemClock::default()))
}

fn main() -> eframe::Result {
    log::info!(
        "speccraft {} ({}, built {}) on {} {}",
        env!("CARGO_PKG_VERSION"),
        env!("SC_GIT_HASH"),
        env!("SC_BUILD_DATE"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Ok(instance) = claim_instance(&args) else {
        return Ok(());
    };
    let (launch, unknown) = Launch::parse(args);
    for argument in unknown {
        log::warn!("ignored command line argument {argument}");
    }
    let settings = Settings::load();
    let mut flow = workflow(settings.clone());
    let first = first_capture(&launch, &settings);
    let start_hidden = first.is_some();
    if let Some(request) = first {
        flow.start(request);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([560.0, 420.0])
            .with_visible(!start_hidden)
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
        Box::new(move |cc| {
            let (shell, notices) = app::Shell::start(&cc.egui_ctx, instance, &settings.keymap);
            let config = Config {
                settings_path: config_path(),
                start_hidden,
            };
            let mut app = App::new(&cc.egui_ctx, flow, shell, config);
            app.announce_later(notices);
            Ok(Box::new(app))
        }),
    )
}
