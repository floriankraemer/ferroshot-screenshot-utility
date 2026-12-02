//! Command line of the GUI binary: Spectacle compatible flags that start a capture right away.

use crate::session::CaptureRequest;
use ferroshot_core::capture::{CaptureMode, CaptureOptions};
use ferroshot_core::geometry::Rect;
use ferroshot_core::settings::{MAX_DELAY_MS, Settings};
use std::iter::Peekable;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub mode: Option<CaptureMode>,
    pub pointer: bool,
    pub no_decorations: bool,
    pub no_shadow: bool,
    pub delay_ms: Option<u32>,
}

impl Launch {
    /// Reads the flags after the program name. Unknown arguments are returned so the caller can log them.
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> (Self, Vec<String>) {
        let mut launch = Self::default();
        let mut unknown = Vec::new();
        let mut args = args.into_iter().peekable();
        while let Some(arg) = args.next() {
            if let Some(mode) = mode_flag(&arg) {
                launch.mode = Some(mode);
            } else if let Some(text) = arg.strip_prefix("--region=") {
                launch.mode = parse_region(text).map(CaptureMode::Region).or(launch.mode);
            } else if let Some(delay) = delay_flag(&arg, &mut args) {
                match delay {
                    Some(ms) => launch.delay_ms = Some(ms),
                    None => unknown.push(arg),
                }
            } else if !launch.set_switch(&arg) {
                unknown.push(arg);
            }
        }
        (launch, unknown)
    }

    fn set_switch(&mut self, arg: &str) -> bool {
        match arg {
            "-p" | "--pointer" => self.pointer = true,
            "-e" | "--no-decoration" => self.no_decorations = true,
            "-s" | "--no-shadow" => self.no_shadow = true,
            _ => return false,
        }
        true
    }

    /// The capture this launch asks for, with the saved options changed by the flags.
    pub fn request(&self, settings: &Settings) -> Option<CaptureRequest> {
        let mode = self.mode?;
        let mut options: CaptureOptions = settings.capture_options();
        options.include_pointer |= self.pointer;
        options.include_decorations &= !self.no_decorations;
        options.include_shadow &= !self.no_shadow;
        options.delay_ms = self.delay_ms.unwrap_or(options.delay_ms).min(MAX_DELAY_MS);
        Some(CaptureRequest::new(mode).with_options(options))
    }
}

fn mode_flag(arg: &str) -> Option<CaptureMode> {
    match arg {
        "-f" | "--fullscreen" => Some(CaptureMode::FullScreen),
        "-m" | "--current" => Some(CaptureMode::CurrentMonitor),
        "-a" | "--activewindow" => Some(CaptureMode::ActiveWindow),
        "-u" | "--windowundercursor" | "-t" | "--transientonly" => {
            Some(CaptureMode::WindowUnderCursor)
        }
        "-r" | "--region" => Some(CaptureMode::Region(Rect::default())),
        _ => None,
    }
}

/// `None` when `arg` is no delay flag; `Some(None)` when it lacks a usable value. A following flag is never its value.
fn delay_flag(arg: &str, rest: &mut Peekable<impl Iterator<Item = String>>) -> Option<Option<u32>> {
    if let Some(text) = arg.strip_prefix("--delay=") {
        return Some(text.parse().ok());
    }
    if arg != "--delay" && arg != "-d" {
        return None;
    }
    let value = rest.next_if(|next| !next.starts_with('-'));
    Some(value.and_then(|text| text.parse().ok()))
}

/// `X,Y,WxH` in desktop pixels.
fn parse_region(text: &str) -> Option<Rect> {
    let mut parts = text.splitn(3, ',');
    let (x, y) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    let (w, h) = parts.next()?.split_once('x')?;
    Some(Rect::new(x, y, w.parse().ok()?, h.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> (Launch, Vec<String>) {
        Launch::parse(args.iter().map(|a| (*a).to_owned()))
    }

    #[test]
    fn no_flags_means_no_capture() {
        let (launch, unknown) = parse(&[]);
        assert_eq!(launch.request(&Settings::default()), None);
        assert!(unknown.is_empty());
    }

    #[test]
    fn mode_flags_pick_the_mode_and_the_last_one_wins() {
        assert_eq!(parse(&["-a"]).0.mode, Some(CaptureMode::ActiveWindow));
        assert_eq!(
            parse(&["-f", "-m"]).0.mode,
            Some(CaptureMode::CurrentMonitor)
        );
        assert_eq!(
            parse(&["--region"]).0.mode,
            Some(CaptureMode::Region(Rect::default()))
        );
    }

    #[test]
    fn a_region_flag_can_carry_a_rectangle() {
        let (launch, _) = parse(&["--region=-800,0,400x300"]);
        assert_eq!(
            launch.mode,
            Some(CaptureMode::Region(Rect::new(-800, 0, 400, 300)))
        );
        assert_eq!(parse(&["--region=nonsense"]).0.mode, None);
    }

    #[test]
    fn switches_change_the_options_of_the_request() {
        let (launch, _) = parse(&["-f", "-p", "-e", "-s", "-d", "1500"]);
        let request = launch.request(&Settings::default()).unwrap();
        let options = request.options.unwrap();
        assert!(options.include_pointer);
        assert!(!options.include_decorations);
        assert_eq!(options.delay_ms, 1500);
    }

    #[test]
    fn a_delay_does_not_swallow_the_flag_after_it() {
        let (launch, unknown) = parse(&["-d", "-f"]);
        assert_eq!(launch.mode, Some(CaptureMode::FullScreen));
        assert_eq!(launch.delay_ms, None);
        assert_eq!(unknown, vec!["-d".to_owned()]);
    }

    #[test]
    fn a_delay_can_be_attached_with_an_equals_sign() {
        let (launch, unknown) = parse(&["--delay=2500", "-f"]);
        assert_eq!(launch.delay_ms, Some(2500));
        assert!(unknown.is_empty());
        assert_eq!(parse(&["--delay", "300"]).0.delay_ms, Some(300));
    }

    #[test]
    fn unknown_arguments_are_reported() {
        assert_eq!(parse(&["--bogus", "-f"]).1, vec!["--bogus".to_owned()]);
    }
}
