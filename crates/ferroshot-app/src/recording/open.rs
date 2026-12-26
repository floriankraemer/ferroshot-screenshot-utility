//! Opening the project file of an earlier recording. The file is untrusted input.

use super::files::EXTENSION;
use ferroshot_record::RecordError;
use ferroshot_record::project::Project;
use std::path::PathBuf;

/// A recording of an earlier run that can be exported.
#[derive(Debug, PartialEq)]
pub struct Opened {
    pub video: PathBuf,
    pub project: PathBuf,
}

#[derive(Debug, PartialEq)]
pub enum OpenError {
    /// The video the project belongs to is not next to it.
    NoVideo(PathBuf),
    /// Written by a newer version of the application.
    TooNew,
    Unreadable(RecordError),
}

/// The video is found by inverting [`ferroshot_record::project::path_for`].
pub fn open(project: PathBuf) -> Result<Opened, OpenError> {
    Project::read(&project).map_err(classify)?;
    let video = project.with_extension(EXTENSION);
    if !video.is_file() {
        return Err(OpenError::NoVideo(video));
    }
    Ok(Opened { video, project })
}

fn classify(err: RecordError) -> OpenError {
    match err {
        RecordError::NewerProject => OpenError::TooNew,
        other => OpenError::Unreadable(other),
    }
}
