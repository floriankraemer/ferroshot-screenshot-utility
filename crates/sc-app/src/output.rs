//! What happens to a finished capture: save, copy, open. Every step reports an [`Outcome`] or an [`OutputError`].

use crate::clipboard::{ClipboardError, ClipboardSink};
use crate::clock::{LocalWallClock, WallClock};
use image::RgbaImage;
use sc_core::annotate::Document;
use sc_core::encode::{self, EncodeError, ImageFormat};
use sc_core::naming::{DateTimeParts, render_template, unique_path};
use sc_core::settings::{AfterCapture, Settings};
use std::fmt;
use std::path::{Path, PathBuf};

const MAX_COUNTER: u32 = 999;

/// The image being exported: the base picture, its annotations and the title of the captured window.
pub struct Source<'a> {
    pub base: &'a RgbaImage,
    pub document: &'a Document,
    pub title: Option<&'a str>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Saved(PathBuf),
    ImageCopied,
    PathCopied(PathBuf),
    FolderOpened(PathBuf),
    OpenedWith { file: PathBuf, app: String },
    EditorRequested,
}

#[derive(Debug)]
pub enum OutputError {
    Encode(EncodeError),
    Clipboard(ClipboardError),
    Io(std::io::Error),
    Launch(String),
}

impl fmt::Display for OutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Encode(err) => err.fmt(f),
            Self::Clipboard(err) => err.fmt(f),
            Self::Io(err) => write!(f, "file system error: {err}"),
            Self::Launch(why) => write!(f, "cannot open: {why}"),
        }
    }
}

impl std::error::Error for OutputError {}

impl From<EncodeError> for OutputError {
    fn from(err: EncodeError) -> Self {
        Self::Encode(err)
    }
}

impl From<ClipboardError> for OutputError {
    fn from(err: ClipboardError) -> Self {
        Self::Clipboard(err)
    }
}

impl From<std::io::Error> for OutputError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

/// Starts other programs. The GUI uses [`SystemLauncher`]; tests record the calls.
pub trait Launcher {
    fn open_folder(&self, dir: &Path) -> Result<(), OutputError>;
    fn open_with(&self, file: &Path, app: &str) -> Result<(), OutputError>;
}

#[derive(Debug, Default)]
pub struct SystemLauncher;

impl Launcher for SystemLauncher {
    fn open_folder(&self, dir: &Path) -> Result<(), OutputError> {
        open::that(dir).map_err(|err| OutputError::Launch(err.to_string()))
    }

    fn open_with(&self, file: &Path, app: &str) -> Result<(), OutputError> {
        open::with(file, app).map_err(|err| OutputError::Launch(err.to_string()))
    }
}

pub struct Output {
    clipboard: Box<dyn ClipboardSink>,
    launcher: Box<dyn Launcher>,
    wall: Box<dyn WallClock>,
}

impl Output {
    pub fn new(
        clipboard: Box<dyn ClipboardSink>,
        launcher: Box<dyn Launcher>,
        wall: Box<dyn WallClock>,
    ) -> Self {
        Self {
            clipboard,
            launcher,
            wall,
        }
    }

    /// Runs the configured after-capture action. One result per step so the GUI can notify about each.
    pub fn apply(
        &self,
        after: AfterCapture,
        settings: &Settings,
        source: &Source,
    ) -> Vec<Result<Outcome, OutputError>> {
        match after {
            AfterCapture::OpenEditor => vec![Ok(Outcome::EditorRequested)],
            AfterCapture::Save => vec![self.save(settings, source)],
            AfterCapture::CopyToClipboard => vec![self.copy_image(source)],
            AfterCapture::SaveAndCopy => vec![self.save(settings, source), self.copy_image(source)],
        }
    }

    /// Saves into `settings.save_dir` under the file name template; an existing file is never overwritten.
    pub fn save(&self, settings: &Settings, source: &Source) -> Result<Outcome, OutputError> {
        std::fs::create_dir_all(&settings.save_dir)?;
        let path = free_path(settings, &self.wall.now(), source.title.unwrap_or(""));
        write_image(&path, settings.format, settings, source)?;
        Ok(Outcome::Saved(path))
    }

    /// Saves to a path the user picked. The format follows its extension; an unknown extension gets the default format's.
    pub fn save_as(
        &self,
        settings: &Settings,
        source: &Source,
        path: &Path,
    ) -> Result<Outcome, OutputError> {
        let (path, format) = match encode::format_from_path(path) {
            Some(format) => (path.to_path_buf(), format),
            None => (append_extension(path, settings.format), settings.format),
        };
        write_image(&path, format, settings, source)?;
        Ok(Outcome::Saved(path))
    }

    pub fn copy_image(&self, source: &Source) -> Result<Outcome, OutputError> {
        let image = source.document.render(source.base);
        self.clipboard.set_image(&image)?;
        Ok(Outcome::ImageCopied)
    }

    pub fn copy_path(&self, path: &Path) -> Result<Outcome, OutputError> {
        self.clipboard.set_text(&path.to_string_lossy())?;
        Ok(Outcome::PathCopied(path.to_path_buf()))
    }

    /// Opens the folder that contains `file`.
    pub fn open_folder(&self, file: &Path) -> Result<Outcome, OutputError> {
        let dir = file.parent().filter(|p| !p.as_os_str().is_empty());
        self.open_dir(dir.unwrap_or(Path::new(".")))
    }

    pub fn open_dir(&self, dir: &Path) -> Result<Outcome, OutputError> {
        self.launcher.open_folder(dir)?;
        Ok(Outcome::FolderOpened(dir.to_path_buf()))
    }

    pub fn open_with(&self, file: &Path, app: &str) -> Result<Outcome, OutputError> {
        self.launcher.open_with(file, app)?;
        Ok(Outcome::OpenedWith {
            file: file.to_path_buf(),
            app: app.to_owned(),
        })
    }
}

/// The file name the next save would get, for a live preview next to the template field.
pub fn filename_preview(settings: &Settings, title: &str) -> String {
    let name = render_template(&settings.filename_template, &LocalWallClock.now(), title, 1);
    format!("{name}.{}", settings.format.extension())
}

fn write_image(
    path: &Path,
    format: ImageFormat,
    settings: &Settings,
    source: &Source,
) -> Result<(), OutputError> {
    let image = source.document.render(source.base);
    encode::save(&image, path, format, settings.quality)?;
    Ok(())
}

fn append_extension(path: &Path, format: ImageFormat) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(format.extension());
    PathBuf::from(name)
}

/// First unused file for the template. A template with a counter placeholder counts up;
/// one without falls back to a `-2`, `-3` suffix.
fn free_path(settings: &Settings, now: &DateTimeParts, title: &str) -> PathBuf {
    let (dir, ext) = (&settings.save_dir, settings.format.extension());
    let name_for = |n| render_template(&settings.filename_template, now, title, n);
    let first = name_for(1);
    if first == name_for(2) {
        return unique_path(dir, &first, ext);
    }
    (1..=MAX_COUNTER)
        .map(|n| dir.join(format!("{}.{ext}", name_for(n))))
        .find(|path| !path.exists())
        .unwrap_or_else(|| unique_path(dir, &first, ext))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_preview_applies_the_template_and_the_format_extension() {
        let settings = Settings {
            filename_template: "shot_%d".into(),
            format: ImageFormat::Jpeg,
            ..Settings::default()
        };
        assert_eq!(filename_preview(&settings, "x"), "shot_1.jpg");
    }

    use super::*;
    use crate::clock::FixedWallClock;
    use image::Rgba;
    use sc_core::annotate::Shape;
    use sc_core::geometry::Rect;
    use std::cell::RefCell;
    use std::rc::Rc;

    const NOW: DateTimeParts = DateTimeParts {
        year: 2026,
        month: 3,
        day: 4,
        hour: 5,
        minute: 6,
        second: 7,
    };

    #[derive(Default)]
    struct Recorded {
        images: Vec<(u32, u32)>,
        texts: Vec<String>,
        launched: Vec<String>,
    }

    struct Fake(Rc<RefCell<Recorded>>);

    impl ClipboardSink for Fake {
        fn set_image(&self, image: &RgbaImage) -> Result<(), ClipboardError> {
            self.0.borrow_mut().images.push(image.dimensions());
            Ok(())
        }

        fn set_text(&self, text: &str) -> Result<(), ClipboardError> {
            self.0.borrow_mut().texts.push(text.to_owned());
            Ok(())
        }
    }

    impl Launcher for Fake {
        fn open_folder(&self, dir: &Path) -> Result<(), OutputError> {
            self.0
                .borrow_mut()
                .launched
                .push(format!("folder {}", dir.display()));
            Ok(())
        }

        fn open_with(&self, file: &Path, app: &str) -> Result<(), OutputError> {
            let call = format!("{app} {}", file.display());
            self.0.borrow_mut().launched.push(call);
            Ok(())
        }
    }

    struct Failing;

    impl ClipboardSink for Failing {
        fn set_image(&self, _: &RgbaImage) -> Result<(), ClipboardError> {
            Err(ClipboardError("no display".into()))
        }

        fn set_text(&self, _: &str) -> Result<(), ClipboardError> {
            Err(ClipboardError("no display".into()))
        }
    }

    fn output() -> (Output, Rc<RefCell<Recorded>>) {
        let log = Rc::new(RefCell::new(Recorded::default()));
        let output = Output::new(
            Box::new(Fake(log.clone())),
            Box::new(Fake(log.clone())),
            Box::new(FixedWallClock(NOW)),
        );
        (output, log)
    }

    fn settings_in(dir: &Path, template: &str) -> Settings {
        Settings {
            save_dir: dir.join("shots"),
            filename_template: template.into(),
            ..Settings::default()
        }
    }

    fn white() -> RgbaImage {
        RgbaImage::from_pixel(6, 4, Rgba([255, 255, 255, 255]))
    }

    fn saved_path(outcome: Outcome) -> PathBuf {
        match outcome {
            Outcome::Saved(path) => path,
            other => panic!("expected Saved, got {other:?}"),
        }
    }

    #[test]
    fn save_uses_the_template_title_and_creates_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (output, _) = output();
        let settings = settings_in(dir.path(), "%Y-%M-%D_%T");
        let (base, document) = (white(), Document::default());
        let source = Source {
            base: &base,
            document: &document,
            title: Some("My: App"),
        };
        let path = saved_path(output.save(&settings, &source).unwrap());
        assert_eq!(path, dir.path().join("shots/2026-03-04_My_ App.png"));
        assert!(path.exists());
    }

    #[test]
    fn save_never_overwrites_a_template_without_counter() {
        let dir = tempfile::tempdir().unwrap();
        let (output, _) = output();
        let settings = settings_in(dir.path(), "shot");
        let (base, document) = (white(), Document::default());
        let source = Source {
            base: &base,
            document: &document,
            title: None,
        };
        let first = saved_path(output.save(&settings, &source).unwrap());
        let second = saved_path(output.save(&settings, &source).unwrap());
        assert_eq!(first.file_name().unwrap(), "shot.png");
        assert_eq!(second.file_name().unwrap(), "shot-2.png");
    }

    #[test]
    fn save_counts_up_for_a_template_with_a_counter() {
        let dir = tempfile::tempdir().unwrap();
        let (output, _) = output();
        let settings = settings_in(dir.path(), "shot_%d");
        let (base, document) = (white(), Document::default());
        let source = Source {
            base: &base,
            document: &document,
            title: None,
        };
        output.save(&settings, &source).unwrap();
        let second = saved_path(output.save(&settings, &source).unwrap());
        assert_eq!(second.file_name().unwrap(), "shot_2.png");
    }

    #[test]
    fn the_saved_file_contains_the_annotations() {
        let dir = tempfile::tempdir().unwrap();
        let (output, _) = output();
        let settings = settings_in(dir.path(), "x");
        let base = white();
        let mut document = Document::default();
        document.add(Shape::Blur {
            rect: Rect::new(0, 0, 0, 0),
        });
        document.add(Shape::Rect {
            rect: Rect::new(0, 0, 6, 4),
            stroke: sc_core::annotate::Stroke {
                color: [255, 0, 0, 255],
                width: 1.0,
            },
            fill: Some([255, 0, 0, 255]),
        });
        let source = Source {
            base: &base,
            document: &document,
            title: None,
        };
        let path = saved_path(output.save(&settings, &source).unwrap());
        let saved = image::open(path).unwrap().to_rgba8();
        assert_eq!(*saved.get_pixel(3, 2), Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn save_as_follows_the_extension_and_appends_one_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let (output, _) = output();
        let settings = settings_in(dir.path(), "x");
        let (base, document) = (white(), Document::default());
        let source = Source {
            base: &base,
            document: &document,
            title: None,
        };
        let bmp = saved_path(
            output
                .save_as(&settings, &source, &dir.path().join("a.BMP"))
                .unwrap(),
        );
        assert_eq!(
            image::ImageReader::open(&bmp)
                .unwrap()
                .with_guessed_format()
                .unwrap()
                .format(),
            Some(image::ImageFormat::Bmp)
        );
        let bare = saved_path(
            output
                .save_as(&settings, &source, &dir.path().join("b"))
                .unwrap(),
        );
        assert_eq!(bare, dir.path().join("b.png"));
    }

    #[test]
    fn after_capture_actions_map_to_steps() {
        let dir = tempfile::tempdir().unwrap();
        let (output, log) = output();
        let settings = settings_in(dir.path(), "y");
        let (base, document) = (white(), Document::default());
        let source = Source {
            base: &base,
            document: &document,
            title: None,
        };
        let steps = |after| output.apply(after, &settings, &source).len();
        assert_eq!(steps(AfterCapture::OpenEditor), 1);
        assert_eq!(steps(AfterCapture::Save), 1);
        assert_eq!(steps(AfterCapture::CopyToClipboard), 1);
        assert_eq!(steps(AfterCapture::SaveAndCopy), 2);
        assert_eq!(log.borrow().images.len(), 2);
        assert!(matches!(
            output.apply(AfterCapture::OpenEditor, &settings, &source)[0],
            Ok(Outcome::EditorRequested)
        ));
    }

    #[test]
    fn a_clipboard_failure_does_not_stop_the_save() {
        let dir = tempfile::tempdir().unwrap();
        let output = Output::new(
            Box::new(Failing),
            Box::new(SystemLauncher),
            Box::new(FixedWallClock(NOW)),
        );
        let settings = settings_in(dir.path(), "z");
        let (base, document) = (white(), Document::default());
        let source = Source {
            base: &base,
            document: &document,
            title: None,
        };
        let results = output.apply(AfterCapture::SaveAndCopy, &settings, &source);
        assert!(results[0].is_ok());
        assert!(matches!(results[1], Err(OutputError::Clipboard(_))));
    }

    #[test]
    fn copy_path_and_launchers_forward_to_their_ports() {
        let (output, log) = output();
        let file = Path::new("/shots/a.png");
        assert_eq!(
            output.copy_path(file).unwrap(),
            Outcome::PathCopied(file.into())
        );
        assert_eq!(
            output.open_folder(file).unwrap(),
            Outcome::FolderOpened("/shots".into())
        );
        output.open_with(file, "gimp").unwrap();
        let log = log.borrow();
        assert_eq!(log.texts, ["/shots/a.png"]);
        assert_eq!(log.launched, ["folder /shots", "gimp /shots/a.png"]);
    }
}
