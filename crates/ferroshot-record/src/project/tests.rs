use super::*;
use crate::{InputEvent, InputKind, Modifiers, Point, PointerImage, RecordError};
use std::sync::Arc;
use std::time::Duration;

const HEADER: Header = Header {
    version: VERSION,
    width: 1920,
    height: 1080,
    fps: 60,
    scale: 1.5,
};

fn entries() -> Vec<Entry> {
    let image = Arc::new(PointerImage {
        width: 2,
        height: 1,
        hotspot: Point { x: 1, y: 0 },
        rgba: vec![7; 8],
    });
    let key = InputKind::Key {
        label: "S".into(),
        modifiers: Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
        pressed: true,
    };
    let pointer = |ms, image| Entry::Pointer {
        at: Duration::from_millis(ms),
        image,
    };
    vec![
        pointer(0, Some(image.clone())),
        Entry::Input(InputEvent {
            at: Duration::from_millis(5),
            kind: key,
        }),
        pointer(8, None),
        pointer(9, Some(image)),
    ]
}

fn written(path: &Path) -> String {
    let mut writer = Writer::create(path, &HEADER).unwrap();
    for entry in entries() {
        writer.write(&entry).unwrap();
    }
    writer.finish().unwrap();
    std::fs::read_to_string(path).unwrap()
}

fn read_text(text: &str) -> crate::Result<Project> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p");
    std::fs::write(&path, text).unwrap();
    Project::read(&path)
}

#[test]
fn a_written_project_reads_back_and_stores_images_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = path_for(&dir.path().join("clip.mp4"));
    let text = written(&path);
    assert_eq!(text.matches("\"rgba\"").count(), 1);
    let project = Project::read(&path).unwrap();
    assert_eq!(project.header, HEADER);
    assert_eq!(project.entries, entries());
}

#[cfg(unix)]
#[test]
fn only_the_owner_can_read_it_even_when_replacing_a_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p");
    std::fs::write(&path, "old").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    written(&path);
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_truncated_last_line_is_skipped_but_a_broken_line_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let text = written(&dir.path().join("p"));
    let cut = &text[..text.len() - 5];
    assert_eq!(read_text(cut).unwrap().entries.len(), 3);
    let broken = format!("{cut}\n{{}}\n");
    assert!(matches!(read_text(&broken), Err(RecordError::Backend(_))));
}

#[test]
fn unknown_versions_are_refused() {
    let text = "{\"version\":2,\"something\":\"else\"}\n";
    assert!(matches!(read_text(text), Err(RecordError::Unsupported(_))));
}

#[test]
fn hostile_content_is_refused_without_being_quoted() {
    let header = serde_json::to_string(&HEADER).unwrap();
    let pointer = r#"{"pointer":{"at":{"secs":0,"nanos":0},"image":3}}"#;
    let image = r#"{"image":{"width":9999,"height":1,"hotspot":{"x":0,"y":0},"rgba":[]}}"#;
    let cases = [
        String::new(),
        header.replace("1920", "4000000000"),
        format!("{header}\n{pointer}\n"),
        format!("{header}\n{image}\n"),
        format!("{header}\n{{\"input\":\"hunter2\"}}\n"),
        format!("{header}\n{}", " ".repeat((4 << 20) + 1)),
    ];
    for text in cases {
        let error = read_text(&text).unwrap_err();
        assert!(!error.to_string().contains("hunter2"));
    }
}
