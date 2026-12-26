//! Where a recording and an export are written. Existing files are never overwritten.

use ferroshot_core::naming::{DateTimeParts, candidate_paths, render_template};
use ferroshot_core::settings::recording::RecordingSettings;
use ferroshot_record::project;
use std::path::{Path, PathBuf};

pub(super) const EXTENSION: &str = "mp4";

// ponytail: exists-then-create, not reserved; a file made in between by another program would be
// replaced. Reserving needs the backends to accept an existing empty file.
fn first_free(candidates: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates
        .into_iter()
        .find(|path| !path.exists() && !project::path_for(path).exists())
}

/// Creates the recording folder and returns a free file name in it.
pub fn recording_path(
    settings: &RecordingSettings,
    now: &DateTimeParts,
) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(&settings.save_dir)?;
    let candidates = candidate_paths(
        &settings.save_dir,
        &settings.filename_template,
        now,
        "",
        EXTENSION,
    );
    first_free(candidates).ok_or_else(|| std::io::ErrorKind::AlreadyExists.into())
}

/// A free `<name>_export.mp4` next to the recording.
pub fn export_path(video: &Path, now: &DateTimeParts) -> std::io::Result<PathBuf> {
    let dir = video.parent().unwrap_or(Path::new("."));
    let stem = video.file_stem().unwrap_or_default().to_string_lossy();
    let template = format!("{}_export", stem.replace('%', "%%"));
    let candidates = candidate_paths(dir, &template, now, "", EXTENSION);
    first_free(candidates).ok_or_else(|| std::io::ErrorKind::AlreadyExists.into())
}

/// The file name the next recording would get, for the settings preview.
pub fn name_preview(settings: &RecordingSettings, now: &DateTimeParts) -> String {
    let name = render_template(&settings.filename_template, now, "", 1);
    format!("{name}.{EXTENSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: DateTimeParts = DateTimeParts {
        year: 2026,
        month: 1,
        day: 2,
        hour: 3,
        minute: 4,
        second: 5,
    };

    #[test]
    fn an_existing_recording_or_project_is_never_reused() {
        let dir = tempfile::tempdir().unwrap();
        let settings = RecordingSettings {
            save_dir: dir.path().to_path_buf(),
            filename_template: "clip".into(),
            ..RecordingSettings::default()
        };
        assert_eq!(
            recording_path(&settings, &NOW).unwrap(),
            dir.path().join("clip.mp4")
        );
        std::fs::write(dir.path().join("clip.mp4"), b"x").unwrap();
        std::fs::write(project::path_for(&dir.path().join("clip-2.mp4")), b"x").unwrap();
        assert_eq!(
            recording_path(&settings, &NOW).unwrap(),
            dir.path().join("clip-3.mp4")
        );
    }

    #[test]
    fn an_export_keeps_percent_signs_of_the_recording_name() {
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("50%Y.mp4");
        assert_eq!(
            export_path(&video, &NOW).unwrap(),
            dir.path().join("50%Y_export.mp4")
        );
    }
}
