use clap::{ArgGroup, Parser};
use ferroshot_core::geometry::Rect;
use std::path::PathBuf;

/// Mirrors the Spectacle command line. Flags that need a GUI are accepted and have no effect.
#[derive(Parser, Debug)]
#[command(
    name = "ferroshot",
    version,
    about = "Screenshot and annotation tool",
    arg_required_else_help = true,
    group(ArgGroup::new("mode").args([
        "fullscreen", "current", "activewindow", "windowundercursor", "transientonly", "region", "monitor"
    ])),
    group(ArgGroup::new("copy").args(["copy_image", "copy_path"]))
)]
pub struct Args {
    /// Capture the entire desktop
    #[arg(short = 'f', long)]
    pub fullscreen: bool,
    /// Capture the monitor under the pointer
    #[arg(short = 'm', long)]
    pub current: bool,
    /// Capture the active window
    #[arg(short = 'a', long)]
    pub activewindow: bool,
    /// Capture the window under the pointer
    #[arg(short = 'u', long)]
    pub windowundercursor: bool,
    /// Same as --windowundercursor
    #[arg(short = 't', long)]
    pub transientonly: bool,
    /// Capture a region given as X,Y,WxH in desktop pixels; use --region=-800,0,400x300 for negative X
    #[arg(short = 'r', long, value_name = "X,Y,WxH", num_args = 0..=1, value_parser = parse_region)]
    pub region: Option<Option<Rect>>,
    /// Capture the monitor with this id (see --list-monitors)
    #[arg(long, value_name = "ID")]
    pub monitor: Option<u32>,
    /// Run without a window; this is always the case
    #[arg(short = 'b', long)]
    pub background: bool,
    /// Accepted for compatibility; nothing is ever notified
    #[arg(short = 'n', long)]
    pub nonotify: bool,
    /// Save to FILE (format from the extension, overwrites); '-' writes a PNG to stdout
    #[arg(short = 'o', long, value_name = "FILE")]
    pub output: Option<PathBuf>,
    /// Wait this many milliseconds before capturing
    #[arg(short = 'd', long, value_name = "MS")]
    pub delay: Option<u32>,
    /// Wait for Enter on stdin before capturing
    #[arg(short = 'w', long)]
    pub onclick: bool,
    /// Include the mouse pointer
    #[arg(short = 'p', long)]
    pub pointer: bool,
    /// Leave out window decorations
    #[arg(short = 'e', long)]
    pub no_decoration: bool,
    /// Leave out the window shadow
    #[arg(short = 's', long)]
    pub no_shadow: bool,
    /// Copy the image to the clipboard; without --output no file is written
    #[arg(short = 'c', long)]
    pub copy_image: bool,
    /// Copy the path of the saved file to the clipboard
    #[arg(short = 'C', long)]
    pub copy_path: bool,
    /// Print id, name, geometry, scale and primary flag of every monitor
    #[arg(short = 'l', long, conflicts_with_all = ["output", "copy_image", "copy_path"])]
    pub list_monitors: bool,
    /// Print --list-monitors as JSON
    #[arg(long, requires = "list_monitors")]
    pub json: bool,
    /// Accepted for compatibility; every run is its own process
    #[arg(short = 'i', long)]
    pub new_instance: bool,
}

fn parse_region(text: &str) -> Result<Rect, String> {
    let invalid = || format!("'{text}' is not X,Y,WxH with a size above zero");
    let (position, size) = text.rsplit_once(',').ok_or_else(invalid)?;
    let (x, y) = position.split_once(',').ok_or_else(invalid)?;
    let (w, h) = size.split_once('x').ok_or_else(invalid)?;
    let number = |part: &str| part.trim().parse::<i32>().map_err(|_| invalid());
    let (w, h) = (number(w)?, number(h)?);
    if w <= 0 || h <= 0 {
        return Err(invalid());
    }
    Ok(Rect::new(
        number(x)?,
        number(y)?,
        w.unsigned_abs(),
        h.unsigned_abs(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    fn parse(argv: &[&str]) -> Result<Args, clap::Error> {
        Args::try_parse_from([&["ferroshot"], argv].concat())
    }

    #[test]
    fn the_command_definition_is_consistent() {
        Args::command().debug_assert();
    }

    #[test]
    fn region_accepts_negative_origins_and_rejects_empty_sizes() {
        assert_eq!(
            parse_region("10,20,300x200"),
            Ok(Rect::new(10, 20, 300, 200))
        );
        assert_eq!(parse_region("-800,0,5x5"), Ok(Rect::new(-800, 0, 5, 5)));
        assert!(parse_region("10,20,0x5").is_err());
        assert!(parse_region("10,20,300").is_err());
        assert!(parse_region("a,b,1x1").is_err());
    }

    #[test]
    fn region_value_is_optional() {
        assert_eq!(parse(&["-r"]).unwrap().region, Some(None));
        let rect = parse(&["--region=-8,2,4x4"]).unwrap().region;
        assert_eq!(rect, Some(Some(Rect::new(-8, 2, 4, 4))));
    }

    #[test]
    fn only_one_capture_mode_is_allowed() {
        assert!(parse(&["-f", "-a"]).is_err());
        assert!(parse(&["-f", "--monitor", "1"]).is_err());
    }

    #[test]
    fn clipboard_targets_exclude_each_other() {
        assert!(parse(&["-c", "-C"]).is_err());
    }

    #[test]
    fn json_needs_the_monitor_list() {
        assert!(parse(&["--json"]).is_err());
        assert!(parse(&["-l", "--json"]).is_ok());
    }

    #[test]
    fn compatibility_flags_are_accepted() {
        assert!(parse(&["-b", "-n", "-i", "-t", "-f"]).is_err());
        assert!(parse(&["-b", "-n", "-i", "-t"]).is_ok());
    }
}
