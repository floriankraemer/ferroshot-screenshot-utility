use std::fmt;
use std::iter::Peekable;
use std::path::{Path, PathBuf};
use std::str::Chars;

const MAX_NAME_CHARS: usize = 200;
const FALLBACK_NAME: &str = "Screenshot";
const FORBIDDEN_CHARS: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];
const RESERVED_DEVICE_NAMES: &[&str] = &["CON", "PRN", "AUX", "NUL"];

/// Wall-clock time split into the fields a file name template can use. Month and day start at 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTimeParts {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// A file name that would leave the target directory or is not portable.
#[derive(Debug, PartialEq, Eq)]
pub struct UnsafeName(pub String);

impl fmt::Display for UnsafeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "'{}' is not a plain file name", self.0)
    }
}

impl std::error::Error for UnsafeName {}

/// Expands a Spectacle style file name template: `%Y %y %M %D %H %m %S` date and time fields, `%T` window title,
/// `%d` (or `%N`) the counter, `%Nd` the counter zero padded to N digits, `%%` a literal percent sign.
/// Unknown placeholders stay as written. The result is always a safe single file name component.
pub fn render_template(tpl: &str, now: &DateTimeParts, title: &str, counter: u32) -> String {
    let title = scrub(title);
    let mut out = String::new();
    let mut chars = tpl.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let digits = take_digits(&mut chars);
        let Some(spec) = chars.next() else {
            out.push('%');
            out.push_str(&digits);
            break;
        };
        let width = digits.parse().unwrap_or(0);
        match expand(spec, width, now, &title, counter) {
            Some(text) => out.push_str(&text),
            None => out.push_str(&format!("%{digits}{spec}")),
        }
    }
    sanitize_file_name(&out)
}

fn take_digits(chars: &mut Peekable<Chars<'_>>) -> String {
    let mut digits = String::new();
    while let Some(d) = chars.next_if(char::is_ascii_digit) {
        digits.push(d);
    }
    digits
}

fn expand(
    spec: char,
    width: usize,
    now: &DateTimeParts,
    title: &str,
    counter: u32,
) -> Option<String> {
    let two = |v: u8| format!("{v:02}");
    Some(match spec {
        'Y' => format!("{:04}", now.year),
        'y' => format!("{:02}", now.year.rem_euclid(100)),
        'M' => two(now.month),
        'D' => two(now.day),
        'H' => two(now.hour),
        'm' => two(now.minute),
        'S' => two(now.second),
        'T' => title.to_owned(),
        'd' | 'N' => format!("{counter:0width$}"),
        '%' => "%".to_owned(),
        _ => return None,
    })
}

fn scrub(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() || FORBIDDEN_CHARS.contains(&c) {
                '_'
            } else {
                c
            }
        })
        .collect()
}

fn is_reserved(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    if RESERVED_DEVICE_NAMES.contains(&stem.as_str()) {
        return true;
    }
    let numbered = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    numbered.is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
}

/// Turns arbitrary text into one portable file name component: no separators, no Windows forbidden or
/// control characters, no trailing dots or spaces, no reserved device names, at most 200 characters.
pub fn sanitize_file_name(name: &str) -> String {
    let scrubbed = scrub(name);
    let capped: String = scrubbed.chars().take(MAX_NAME_CHARS).collect();
    let trimmed = capped.trim_start().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        return FALLBACK_NAME.to_owned();
    }
    if is_reserved(trimmed) {
        return format!("_{trimmed}");
    }
    trimmed.to_owned()
}

/// Joins a file name onto `dir`, rejecting anything that is not already a plain file name.
pub fn safe_join(dir: &Path, name: &str) -> Result<PathBuf, UnsafeName> {
    if sanitize_file_name(name) != name {
        return Err(UnsafeName(name.to_owned()));
    }
    Ok(dir.join(name))
}

/// `dir/name.ext`, or `dir/name-2.ext`, `-3`... with the first free counter so nothing gets overwritten.
pub fn unique_path(dir: &Path, name: &str, ext: &str) -> PathBuf {
    let name = sanitize_file_name(name);
    let first = dir.join(format!("{name}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2u32..)
        .map(|n| dir.join(format!("{name}-{n}.{ext}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: DateTimeParts = DateTimeParts {
        year: 2026,
        month: 3,
        day: 7,
        hour: 9,
        minute: 5,
        second: 1,
    };

    #[test]
    fn expands_date_time_fields() {
        let out = render_template("%Y-%y-%M-%D_%H%m%S", &NOW, "", 1);
        assert_eq!(out, "2026-26-03-07_090501");
    }

    #[test]
    fn expands_counter_with_and_without_padding() {
        assert_eq!(render_template("a%d", &NOW, "", 7), "a7");
        assert_eq!(render_template("a%3d", &NOW, "", 7), "a007");
        assert_eq!(render_template("a%3N", &NOW, "", 7), "a007");
    }

    #[test]
    fn literal_percent_and_unknown_placeholders() {
        assert_eq!(render_template("100%%_%Q_%", &NOW, "", 1), "100%_%Q_%");
    }

    #[test]
    fn title_cannot_inject_separators() {
        let out = render_template("%T", &NOW, "../../etc/passwd", 1);
        assert!(!out.contains('/') && !out.contains('\\'));
        assert_eq!(out, ".._.._etc_passwd");
    }

    #[test]
    fn template_with_separators_is_flattened() {
        assert_eq!(render_template("a/b\\c", &NOW, "", 1), "a_b_c");
    }

    #[test]
    fn reserved_names_get_a_prefix() {
        for name in ["CON", "nul", "com1", "LPT9.txt", "aux "] {
            assert!(sanitize_file_name(name).starts_with('_'), "{name}");
        }
        assert_eq!(sanitize_file_name("COM10"), "COM10");
        assert_eq!(sanitize_file_name("console"), "console");
    }

    #[test]
    fn trailing_dots_spaces_and_empty_are_fixed() {
        assert_eq!(sanitize_file_name("shot. . "), "shot");
        assert_eq!(sanitize_file_name(" ..."), FALLBACK_NAME);
        assert_eq!(sanitize_file_name(""), FALLBACK_NAME);
    }

    #[test]
    fn long_names_are_capped_on_char_boundaries() {
        let out = sanitize_file_name(&"é".repeat(500));
        assert_eq!(out.chars().count(), MAX_NAME_CHARS);
    }

    #[test]
    fn safe_join_rejects_traversal_and_accepts_plain_names() {
        let dir = Path::new("/shots");
        for bad in ["..", ".", "../x", "a/b", "a\\b", "/abs", "C:x", "", "NUL"] {
            assert!(safe_join(dir, bad).is_err(), "{bad}");
        }
        assert_eq!(safe_join(dir, "a.png").unwrap(), dir.join("a.png"));
    }

    #[test]
    fn unique_path_appends_the_first_free_counter() {
        let dir = tempfile::tempdir().unwrap();
        let first = unique_path(dir.path(), "shot", "png");
        assert_eq!(first, dir.path().join("shot.png"));
        std::fs::write(&first, b"x").unwrap();
        let second = unique_path(dir.path(), "shot", "png");
        assert_eq!(second, dir.path().join("shot-2.png"));
        std::fs::write(&second, b"x").unwrap();
        assert_eq!(
            unique_path(dir.path(), "shot", "png"),
            dir.path().join("shot-3.png")
        );
    }
}
