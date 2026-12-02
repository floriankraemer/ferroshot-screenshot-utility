use std::fmt;
use std::iter::Peekable;
use std::path::{Path, PathBuf};
use std::str::Chars;

const MAX_NAME_BYTES: usize = 240;
const MAX_COUNTER_WIDTH: usize = 20;
const MAX_COUNTER: u32 = 999;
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
/// `%d` (or `%N`) the counter, `%Nd` the counter zero padded to N digits (at most 20), `%%` a literal percent sign.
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
        let width = counter_width(&digits);
        match expand(spec, width, now, &title, counter) {
            Some(text) => out.push_str(&text),
            None => out.push_str(&format!("%{digits}{spec}")),
        }
    }
    sanitize_file_name(&out)
}

fn counter_width(digits: &str) -> usize {
    if digits.is_empty() {
        return 0;
    }
    digits
        .parse()
        .unwrap_or(MAX_COUNTER_WIDTH)
        .min(MAX_COUNTER_WIDTH)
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
/// control characters, no trailing dots or spaces, no reserved device names, at most 240 UTF-8 bytes.
pub fn sanitize_file_name(name: &str) -> String {
    sanitize_to(name, MAX_NAME_BYTES)
}

fn truncate_bytes(text: &str, max: usize) -> &str {
    let end = (0..=max.min(text.len()))
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0);
    &text[..end]
}

fn sanitize_to(name: &str, max_bytes: usize) -> String {
    let scrubbed = scrub(name);
    let capped = truncate_bytes(&scrubbed, max_bytes);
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

/// The paths a save may use, best first. A template with a counter placeholder counts up from 1;
/// one without, or one whose counter ran out, gets a `-2`, `-3` suffix. The file name including `ext`
/// stays within 240 bytes. The caller publishes the first path that is still free.
pub fn candidate_paths<'a>(
    dir: &'a Path,
    template: &'a str,
    now: &'a DateTimeParts,
    title: &'a str,
    ext: &'a str,
) -> impl Iterator<Item = PathBuf> + 'a {
    let budget = MAX_NAME_BYTES.saturating_sub(ext.len() + 1);
    let name_for = move |n| sanitize_to(&render_template(template, now, title, n), budget);
    let first = name_for(1);
    let counted = if first == name_for(2) { 1 } else { MAX_COUNTER };
    let numbered = (1..=counted).map(name_for);
    let suffixed = (2u32..).map(move |n| format!("{first}-{n}"));
    numbered
        .chain(suffixed)
        .map(move |name| dir.join(format!("{name}.{ext}")))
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
    fn long_names_are_capped_by_bytes_on_char_boundaries() {
        let accents = sanitize_file_name(&"é".repeat(500));
        assert_eq!(accents.len(), MAX_NAME_BYTES);
        let cjk = sanitize_file_name(&"窗".repeat(500));
        assert_eq!(cjk.len(), MAX_NAME_BYTES);
        let odd = sanitize_file_name(&format!("a{}", "窗".repeat(500)));
        assert!(odd.len() <= MAX_NAME_BYTES && odd.is_char_boundary(odd.len()));
    }

    #[test]
    fn counter_width_is_capped() {
        let out = render_template("%70000d", &NOW, "", 1);
        assert_eq!(out, format!("{:0>20}", 1));
        let huge = render_template(&format!("%{}d", "9".repeat(40)), &NOW, "", 1);
        assert_eq!(huge.len(), MAX_COUNTER_WIDTH);
    }

    #[test]
    fn a_cjk_window_title_keeps_the_whole_file_name_within_the_limit() {
        let title = "窗口".repeat(200);
        let first = candidate_paths(Path::new("/s"), "%T", &NOW, &title, "webp")
            .next()
            .unwrap();
        let name = first.file_name().unwrap().to_str().unwrap();
        assert!(name.len() <= MAX_NAME_BYTES, "{}", name.len());
        assert!(name.ends_with(".webp"));
    }

    #[test]
    fn safe_join_rejects_traversal_and_accepts_plain_names() {
        let dir = Path::new("/shots");
        for bad in ["..", ".", "../x", "a/b", "a\\b", "/abs", "C:x", "", "NUL"] {
            assert!(safe_join(dir, bad).is_err(), "{bad}");
        }
        assert_eq!(safe_join(dir, "a.png").unwrap(), dir.join("a.png"));
    }

    fn names(template: &str, count: usize) -> Vec<String> {
        candidate_paths(Path::new("/s"), template, &NOW, "", "png")
            .take(count)
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_template_without_counter_gets_numeric_suffixes() {
        assert_eq!(names("shot", 3), ["shot.png", "shot-2.png", "shot-3.png"]);
    }

    #[test]
    fn a_template_with_counter_counts_up_then_falls_back_to_suffixes() {
        assert_eq!(names("s_%d", 3), ["s_1.png", "s_2.png", "s_3.png"]);
        let all = names("s_%d", MAX_COUNTER as usize + 2);
        assert_eq!(all[MAX_COUNTER as usize - 1], "s_999.png");
        assert_eq!(all[MAX_COUNTER as usize], "s_1-2.png");
        assert_eq!(names("s_%3d", 1), ["s_001.png"]);
    }
}
