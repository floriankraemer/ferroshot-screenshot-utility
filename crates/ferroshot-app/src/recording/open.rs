//! Opening the project file of an earlier recording. The file is untrusted input.

use super::files::EXTENSION;
use ferroshot_record::RecordError;
use ferroshot_record::project::{Project, VERSION};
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

/// The recorder contract has no error of its own for a newer version, only this wording.
fn classify(err: RecordError) -> OpenError {
    let version = match &err {
        RecordError::Unsupported(why) => why.strip_prefix("project file version "),
        _ => None,
    };
    let newer = version
        .and_then(|number| number.parse::<u32>().ok())
        .is_some_and(|number| number > VERSION);
    if newer {
        OpenError::TooNew
    } else {
        OpenError::Unreadable(err)
    }
}
