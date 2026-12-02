use clap::Parser;
use ferroshot_cli::args::Args;
use ferroshot_cli::clipboard::{ClipboardError, ClipboardSink};
use ferroshot_cli::error::CliError;
use ferroshot_cli::{Env, run};
use ferroshot_core::capture::sys::mock::{MockBackend, pixel};
use ferroshot_core::capture::{Capture, CaptureBackend, CaptureError, CaptureMode, CaptureOptions};
use ferroshot_core::geometry::{Monitor, Point};
use ferroshot_core::naming::DateTimeParts;
use ferroshot_core::settings::Settings;
use image::RgbaImage;
use std::cell::RefCell;
use std::path::Path;

const NOW: DateTimeParts = DateTimeParts {
    year: 2026,
    month: 12,
    day: 2,
    hour: 9,
    minute: 5,
    second: 7,
};
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Default)]
struct FakeClipboard {
    images: RefCell<Vec<(u32, u32)>>,
    texts: RefCell<Vec<String>>,
}

impl ClipboardSink for FakeClipboard {
    fn set_image(&self, image: &RgbaImage) -> Result<(), ClipboardError> {
        self.images.borrow_mut().push(image.dimensions());
        Ok(())
    }

    fn set_text(&self, text: &str) -> Result<(), ClipboardError> {
        self.texts.borrow_mut().push(text.to_owned());
        Ok(())
    }
}

struct FailingBackend(fn() -> CaptureError);

impl CaptureBackend for FailingBackend {
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError> {
        Err((self.0)())
    }

    fn capture(&self, _: &CaptureMode, _: &CaptureOptions) -> Result<Capture, CaptureError> {
        Err((self.0)())
    }

    fn pointer(&self) -> Option<Point> {
        None
    }
}

struct Run {
    result: Result<(), CliError>,
    stdout: Vec<u8>,
    stderr: String,
}

impl Run {
    fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    fn exit_code(&self) -> Option<u8> {
        self.result.as_ref().err().map(CliError::exit_code)
    }
}

fn settings_in(dir: &Path) -> Settings {
    Settings {
        save_dir: dir.join("shots"),
        filename_template: "Shot_%Y%M%D_%H%m%S".into(),
        ..Settings::default()
    }
}

fn run_with(
    argv: &[&str],
    settings: &Settings,
    backend: &dyn CaptureBackend,
    clipboard: &FakeClipboard,
    stdin: &str,
) -> Run {
    let args = Args::try_parse_from([&["ferroshot"], argv].concat()).unwrap();
    let (mut input, mut stdout, mut stderr) = (stdin.as_bytes(), Vec::new(), Vec::new());
    let mut env = Env {
        now: NOW,
        stdin: &mut input,
        stdout: &mut stdout,
        stderr: &mut stderr,
    };
    let result = run(&args, settings, backend, clipboard, &mut env);
    Run {
        result,
        stdout,
        stderr: String::from_utf8(stderr).unwrap(),
    }
}

fn shoot(argv: &[&str], settings: &Settings) -> Run {
    run_with(
        argv,
        settings,
        &MockBackend::single(),
        &FakeClipboard::default(),
        "",
    )
}

#[test]
fn the_default_destination_is_the_save_dir_with_the_template_name() {
    let dir = tempfile::tempdir().unwrap();
    let settings = settings_in(dir.path());
    let run = shoot(&["-f"], &settings);
    let expected = settings.save_dir.join("Shot_20261202_090507.png");
    assert!(run.result.is_ok());
    assert_eq!(run.stdout_text(), format!("{}\n", expected.display()));
    assert_eq!(
        image::open(&expected).unwrap().to_rgba8().dimensions(),
        (1280, 720)
    );
}

#[test]
fn a_second_default_capture_never_replaces_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let settings = settings_in(dir.path());
    shoot(&["-f"], &settings);
    let second = shoot(&["-f"], &settings);
    assert!(
        second
            .stdout_text()
            .ends_with("Shot_20261202_090507-2.png\n")
    );
}

#[test]
fn output_replaces_an_existing_file_and_picks_the_format_from_the_extension() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("out.jpg");
    std::fs::write(&target, b"old").unwrap();
    let run = shoot(
        &["-f", "-o", target.to_str().unwrap()],
        &settings_in(dir.path()),
    );
    assert!(run.result.is_ok());
    assert!(run.stdout.is_empty());
    assert_eq!(
        image::guess_format(&std::fs::read(&target).unwrap()).unwrap(),
        image::ImageFormat::Jpeg
    );
}

#[test]
fn output_dash_streams_a_png_and_nothing_else_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let run = shoot(&["-f", "-o", "-"], &settings_in(dir.path()));
    assert!(run.result.is_ok());
    assert!(run.stdout.starts_with(PNG_MAGIC));
    assert!(!dir.path().join("shots").exists());
}

#[test]
fn a_region_is_cropped_from_the_desktop() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("region.png");
    let argv = ["-r", "10,20,30x40", "-o", target.to_str().unwrap()];
    assert!(shoot(&argv, &settings_in(dir.path())).result.is_ok());
    let image = image::open(&target).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (30, 40));
    assert_eq!(*image.get_pixel(0, 0), pixel(10, 20));
}

#[test]
fn a_monitor_is_captured_by_id() {
    let dir = tempfile::tempdir().unwrap();
    let run = shoot(&["--monitor", "0", "-o", "-"], &settings_in(dir.path()));
    let image = image::load_from_memory(&run.stdout).unwrap();
    assert_eq!((image.width(), image.height()), (1280, 720));
}

#[test]
fn an_unknown_monitor_is_a_usage_error() {
    let dir = tempfile::tempdir().unwrap();
    let run = shoot(&["--monitor", "7", "-o", "-"], &settings_in(dir.path()));
    assert_eq!(run.exit_code(), Some(2));
}

#[test]
fn copy_image_alone_only_touches_the_clipboard() {
    let dir = tempfile::tempdir().unwrap();
    let clipboard = FakeClipboard::default();
    let settings = settings_in(dir.path());
    let run = run_with(
        &["-m", "-c"],
        &settings,
        &MockBackend::single(),
        &clipboard,
        "",
    );
    assert!(run.result.is_ok());
    assert!(run.stdout.is_empty());
    assert_eq!(*clipboard.images.borrow(), vec![(1280, 720)]);
    assert!(!settings.save_dir.exists());
}

#[test]
fn copy_path_puts_the_saved_file_on_the_clipboard() {
    let dir = tempfile::tempdir().unwrap();
    let clipboard = FakeClipboard::default();
    let settings = settings_in(dir.path());
    let run = run_with(
        &["-f", "-C"],
        &settings,
        &MockBackend::single(),
        &clipboard,
        "",
    );
    let printed = run.stdout_text();
    assert_eq!(
        *clipboard.texts.borrow(),
        vec![printed.trim_end().to_owned()]
    );
}

#[test]
fn onclick_waits_for_enter_and_fails_when_stdin_ends() {
    let dir = tempfile::tempdir().unwrap();
    let settings = settings_in(dir.path());
    let backend = MockBackend::single();
    let clipboard = FakeClipboard::default();
    let pressed = run_with(
        &["-f", "-w", "-o", "-"],
        &settings,
        &backend,
        &clipboard,
        "\n",
    );
    assert!(pressed.result.is_ok());
    assert!(pressed.stderr.contains("Press Enter"));
    let closed = run_with(
        &["-f", "-w", "-o", "-"],
        &settings,
        &backend,
        &clipboard,
        "",
    );
    assert_eq!(closed.exit_code(), Some(2));
}

#[test]
fn a_short_delay_still_captures() {
    let dir = tempfile::tempdir().unwrap();
    let run = shoot(&["-f", "-d", "5", "-o", "-"], &settings_in(dir.path()));
    assert!(run.stdout.starts_with(PNG_MAGIC));
}

#[test]
fn list_monitors_prints_tab_separated_rows_and_json() {
    let dir = tempfile::tempdir().unwrap();
    let settings = settings_in(dir.path());
    assert_eq!(
        shoot(&["-l"], &settings).stdout_text(),
        "0\tMOCK-0\t1280x720+0+0\t1\ttrue\n"
    );
    let json = shoot(&["-l", "--json"], &settings).stdout_text();
    let monitors: Vec<Monitor> = serde_json::from_str(&json).unwrap();
    assert_eq!(monitors.len(), 1);
}

#[test]
fn backend_failures_map_to_distinct_exit_codes() {
    let dir = tempfile::tempdir().unwrap();
    let settings = settings_in(dir.path());
    let code = |make: fn() -> CaptureError| {
        let backend = FailingBackend(make);
        run_with(
            &["-f", "-o", "-"],
            &settings,
            &backend,
            &FakeClipboard::default(),
            "",
        )
        .exit_code()
    };
    assert_eq!(code(|| CaptureError::NoWindow), Some(3));
    assert_eq!(
        code(|| CaptureError::PermissionDenied("consent".into())),
        Some(4)
    );
    assert_eq!(code(|| CaptureError::Unsupported), Some(4));
}

#[test]
fn an_unwritable_save_dir_is_a_write_failure() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("file");
    std::fs::write(&blocker, b"x").unwrap();
    let settings = Settings {
        save_dir: blocker.join("sub"),
        ..settings_in(dir.path())
    };
    assert_eq!(shoot(&["-f"], &settings).exit_code(), Some(5));
}
