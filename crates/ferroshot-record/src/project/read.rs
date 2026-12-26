use super::wire::{Entry, Header, Line, MAX_IMAGE_SIDE, MAX_IMAGES, MAX_LINE, Project, VERSION};
use crate::{InputKind, PointerImage, RecordError, Result};
use serde::Deserialize;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::sync::Arc;

const MAX_FILE: u64 = 512 << 20;
const MAX_ENTRIES: usize = 5_000_000;
const MAX_LABEL: usize = 64;
const MAX_VIDEO_SIDE: u32 = 16_384;

impl Project {
    /// Fails on an unknown [`Header::version`]. A truncated last line, left by a crash, is skipped.
    pub fn read(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        if file.metadata()?.len() > MAX_FILE {
            return Err(RecordError::Unsupported("a project file this large".into()));
        }
        parse(BufReader::new(file.take(MAX_FILE)))
    }
}

fn parse(mut source: impl BufRead) -> Result<Project> {
    let mut buffer = Vec::new();
    if !next_line(&mut source, &mut buffer)? {
        return Err(invalid(1));
    }
    let header = header(&buffer)?;
    let mut entries = Vec::new();
    let mut images = Vec::new();
    let mut number = 1;
    while next_line(&mut source, &mut buffer)? {
        number += 1;
        let complete = buffer.ends_with(b"\n");
        match serde_json::from_slice::<Line>(&buffer) {
            Ok(line) => entries.extend(entry(line, &mut images).ok_or_else(|| invalid(number))?),
            Err(_) if !complete => break,
            Err(_) => return Err(invalid(number)),
        }
        if entries.len() > MAX_ENTRIES {
            return Err(RecordError::Unsupported("this many project entries".into()));
        }
    }
    Ok(Project { header, entries })
}

/// `false` at the end of the file.
fn next_line(source: &mut impl BufRead, buffer: &mut Vec<u8>) -> Result<bool> {
    buffer.clear();
    let read = source
        .by_ref()
        .take(MAX_LINE as u64 + 1)
        .read_until(b'\n', buffer)?;
    if read > MAX_LINE {
        return Err(RecordError::Unsupported("a project line this long".into()));
    }
    Ok(read > 0)
}

/// The version is read on its own first, because other versions may differ in every other field.
fn header(line: &[u8]) -> Result<Header> {
    #[derive(Deserialize)]
    struct Version {
        version: u32,
    }
    let Version { version } = serde_json::from_slice(line).map_err(|_| invalid(1))?;
    if version > VERSION {
        return Err(RecordError::NewerProject);
    }
    if version != VERSION {
        return Err(RecordError::Unsupported(format!(
            "project file version {version}"
        )));
    }
    let header: Header = serde_json::from_slice(line).map_err(|_| invalid(1))?;
    let side = 1..=MAX_VIDEO_SIDE;
    let sane = side.contains(&header.width)
        && side.contains(&header.height)
        && (1..=240).contains(&header.fps)
        && (0.25..=8.0).contains(&header.scale);
    sane.then_some(header).ok_or_else(|| invalid(1))
}

/// `None` for a line that breaks a limit; an image definition yields no entry.
fn entry(line: Line, images: &mut Vec<Arc<PointerImage>>) -> Option<Option<Entry>> {
    match line {
        Line::Input(event) => {
            let event = event.into_owned();
            let fits = match &event.kind {
                InputKind::Key { label, .. } => label.len() <= MAX_LABEL,
                _ => true,
            };
            fits.then_some(Some(Entry::Input(event)))
        }
        Line::Image(image) => {
            let fits = images.len() < MAX_IMAGES && is_valid(&image);
            fits.then(|| images.push(Arc::new(image.into_owned())))?;
            Some(None)
        }
        Line::Pointer { at, image } => {
            let image = match image {
                Some(id) => Some(images.get(id)?.clone()),
                None => None,
            };
            Some(Some(Entry::Pointer { at, image }))
        }
    }
}

fn is_valid(image: &PointerImage) -> bool {
    let side = 1..=MAX_IMAGE_SIDE;
    side.contains(&image.width)
        && side.contains(&image.height)
        && image.rgba.len() == image.width as usize * image.height as usize * 4
}

fn invalid(line: usize) -> RecordError {
    RecordError::Backend(format!("line {line} of the project file is invalid"))
}
