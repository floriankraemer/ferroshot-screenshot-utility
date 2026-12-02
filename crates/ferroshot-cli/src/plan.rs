use crate::args::Args;
use crate::error::CliError;
use ferroshot_core::capture::{CaptureMode, CaptureOptions};
use ferroshot_core::encode::{ImageFormat, format_from_path};
use ferroshot_core::settings::{MAX_DELAY_MS, Settings};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub enum Plan {
    ListMonitors { json: bool },
    Shoot(Shot),
}

#[derive(Debug, PartialEq)]
pub struct Shot {
    pub target: Target,
    pub options: CaptureOptions,
    pub wait_for_key: bool,
    pub quality: u8,
    pub output: Output,
}

#[derive(Debug, PartialEq)]
pub enum Target {
    Mode(CaptureMode),
    Monitor(u32),
}

#[derive(Debug, PartialEq)]
pub struct Output {
    pub dest: Dest,
    pub copy_image: bool,
    pub copy_path: bool,
}

#[derive(Debug, PartialEq)]
pub enum Dest {
    /// Given with `--output`: replaces an existing file.
    File {
        path: PathBuf,
        format: ImageFormat,
    },
    Stdout,
    /// Save directory and file name template from the settings, never replacing a file.
    Auto {
        dir: PathBuf,
        template: String,
        format: ImageFormat,
    },
    ClipboardOnly,
}

/// Turns the command line and the settings into a decision, without capturing anything.
pub fn plan(args: &Args, settings: &Settings) -> Result<Plan, CliError> {
    if args.list_monitors {
        return Ok(Plan::ListMonitors { json: args.json });
    }
    Ok(Plan::Shoot(Shot {
        target: target(args, settings)?,
        options: options(args, settings)?,
        wait_for_key: args.onclick,
        quality: settings.quality,
        output: output(args, settings)?,
    }))
}

fn target(args: &Args, settings: &Settings) -> Result<Target, CliError> {
    if let Some(id) = args.monitor {
        return Ok(Target::Monitor(id));
    }
    if let Some(region) = args.region {
        let rect = region.ok_or_else(|| {
            CliError::usage("--region needs X,Y,WxH because there is no interactive selection")
        })?;
        return Ok(Target::Mode(CaptureMode::Region(rect)));
    }
    Ok(Target::Mode(
        mode_flag(args).unwrap_or(settings.default_mode),
    ))
}

fn mode_flag(args: &Args) -> Option<CaptureMode> {
    let flags = [
        (args.fullscreen, CaptureMode::FullScreen),
        (args.current, CaptureMode::CurrentMonitor),
        (args.activewindow, CaptureMode::ActiveWindow),
        (
            args.windowundercursor || args.transientonly,
            CaptureMode::WindowUnderCursor,
        ),
    ];
    flags.into_iter().find(|(on, _)| *on).map(|(_, mode)| mode)
}

fn options(args: &Args, settings: &Settings) -> Result<CaptureOptions, CliError> {
    let delay_ms = args.delay.unwrap_or(settings.delay_ms);
    if delay_ms > MAX_DELAY_MS {
        return Err(CliError::usage(format!(
            "--delay is at most {MAX_DELAY_MS} milliseconds"
        )));
    }
    Ok(CaptureOptions {
        include_pointer: args.pointer || settings.include_pointer,
        include_decorations: !args.no_decoration && settings.include_decorations,
        include_shadow: !args.no_shadow && settings.include_shadow,
        delay_ms,
    })
}

fn output(args: &Args, settings: &Settings) -> Result<Output, CliError> {
    let dest = destination(args, settings)?;
    if args.copy_path && dest == Dest::Stdout {
        return Err(CliError::usage(
            "--copy-path needs a saved file, not stdout",
        ));
    }
    Ok(Output {
        dest,
        copy_image: args.copy_image,
        copy_path: args.copy_path,
    })
}

fn destination(args: &Args, settings: &Settings) -> Result<Dest, CliError> {
    match &args.output {
        Some(path) if path.as_os_str() == "-" => Ok(Dest::Stdout),
        Some(path) => explicit_file(path),
        None if args.copy_image => Ok(Dest::ClipboardOnly),
        None => Ok(Dest::Auto {
            dir: settings.save_dir.clone(),
            template: settings.filename_template.clone(),
            format: settings.format,
        }),
    }
}

fn explicit_file(path: &Path) -> Result<Dest, CliError> {
    let format = format_from_path(path).ok_or_else(|| {
        CliError::usage(format!(
            "cannot tell the image format of '{}': use .png, .jpg, .webp or .bmp",
            path.display()
        ))
    })?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return Err(CliError::usage(format!(
            "the folder '{}' does not exist",
            parent.display()
        )));
    }
    if path.is_dir() {
        return Err(CliError::usage(format!("'{}' is a folder", path.display())));
    }
    Ok(Dest::File {
        path: path.to_owned(),
        format,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use ferroshot_core::geometry::Rect;

    fn plan_for(argv: &[&str]) -> Result<Plan, CliError> {
        let args = Args::try_parse_from([&["ferroshot"], argv].concat()).unwrap();
        plan(&args, &Settings::default())
    }

    fn shot(argv: &[&str]) -> Shot {
        match plan_for(argv).unwrap() {
            Plan::Shoot(shot) => shot,
            other => panic!("expected a shot, got {other:?}"),
        }
    }

    #[test]
    fn each_mode_flag_selects_its_capture_mode() {
        let mode = |flag: &str| shot(&[flag]).target;
        assert_eq!(mode("-f"), Target::Mode(CaptureMode::FullScreen));
        assert_eq!(mode("-m"), Target::Mode(CaptureMode::CurrentMonitor));
        assert_eq!(mode("-a"), Target::Mode(CaptureMode::ActiveWindow));
        assert_eq!(mode("-u"), Target::Mode(CaptureMode::WindowUnderCursor));
        assert_eq!(mode("-t"), Target::Mode(CaptureMode::WindowUnderCursor));
    }

    #[test]
    fn the_settings_pick_the_mode_when_no_flag_does() {
        let args = Args::try_parse_from(["ferroshot", "-p"]).unwrap();
        let settings = Settings {
            default_mode: CaptureMode::CurrentMonitor,
            ..Settings::default()
        };
        let Plan::Shoot(shot) = plan(&args, &settings).unwrap() else {
            panic!("expected a shot");
        };
        assert_eq!(shot.target, Target::Mode(CaptureMode::CurrentMonitor));
    }

    #[test]
    fn region_and_monitor_targets_carry_their_value() {
        let region = shot(&["-r", "1,2,30x40"]).target;
        assert_eq!(
            region,
            Target::Mode(CaptureMode::Region(Rect::new(1, 2, 30, 40)))
        );
        assert_eq!(shot(&["--monitor", "3"]).target, Target::Monitor(3));
    }

    #[test]
    fn a_region_without_geometry_is_a_usage_error() {
        let err = plan_for(&["-r"]).unwrap_err();
        assert_eq!(err.exit_code(), 2);
    }

    #[test]
    fn switches_override_the_capture_settings() {
        let options = shot(&["-f", "-p", "-e", "-s", "-d", "250"]).options;
        assert!(options.include_pointer);
        assert!(!options.include_decorations);
        assert!(!options.include_shadow);
        assert_eq!(options.delay_ms, 250);
    }

    #[test]
    fn an_excessive_delay_is_a_usage_error() {
        let err = plan_for(&["-f", "-d", "60001"]).unwrap_err();
        assert_eq!(err.exit_code(), 2);
    }

    #[test]
    fn the_monitor_list_ignores_capture_settings() {
        assert_eq!(
            plan_for(&["-l", "--json"]).unwrap(),
            Plan::ListMonitors { json: true }
        );
    }

    #[test]
    fn without_output_the_settings_decide_where_to_save() {
        let dest = shot(&["-f"]).output.dest;
        let defaults = Settings::default();
        assert_eq!(
            dest,
            Dest::Auto {
                dir: defaults.save_dir,
                template: defaults.filename_template,
                format: defaults.format,
            }
        );
    }

    #[test]
    fn copy_image_alone_writes_no_file() {
        let output = shot(&["-f", "-c"]).output;
        assert_eq!(output.dest, Dest::ClipboardOnly);
        assert!(output.copy_image);
    }

    #[test]
    fn dash_means_stdout_and_cannot_be_copied_as_a_path() {
        assert_eq!(shot(&["-f", "-o", "-"]).output.dest, Dest::Stdout);
        assert_eq!(
            plan_for(&["-f", "-o", "-", "-C"]).unwrap_err().exit_code(),
            2
        );
    }

    #[test]
    fn output_files_are_validated() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name).display().to_string();
        let code = |name: &str| {
            plan_for(&["-f", "-o", &path(name)])
                .map(|_| ())
                .map_err(|e| e.exit_code())
        };
        assert_eq!(code("shot.jpeg"), Ok(()));
        assert_eq!(code("shot.txt"), Err(2));
        assert_eq!(code("missing/shot.png"), Err(2));
        std::fs::create_dir(dir.path().join("folder.png")).unwrap();
        assert_eq!(code("folder.png"), Err(2));
    }
}
