use crate::Env;
use crate::clipboard::ClipboardSink;
use crate::deliver::deliver;
use crate::error::CliError;
use crate::plan::{Shot, Target};
use ferroshot_core::capture::{Capture, CaptureBackend, CaptureError, CaptureMode};
use std::time::Duration;

pub fn execute(
    shot: &Shot,
    backend: &dyn CaptureBackend,
    clipboard: &dyn ClipboardSink,
    env: &mut Env,
) -> Result<(), CliError> {
    wait_for_key(shot, env)?;
    wait_for_delay(shot);
    let capture = take(shot, backend)?;
    let title = capture.title.as_deref();
    deliver(
        &shot.output,
        shot.quality,
        &capture.image,
        title,
        clipboard,
        env,
    )
}

fn wait_for_key(shot: &Shot, env: &mut Env) -> Result<(), CliError> {
    if !shot.wait_for_key {
        return Ok(());
    }
    writeln!(env.stderr, "Press Enter to capture").map_err(CliError::output)?;
    let mut line = String::new();
    let read = env.stdin.read_line(&mut line).map_err(CliError::output)?;
    if read == 0 {
        return Err(CliError::usage("stdin closed before Enter was pressed"));
    }
    Ok(())
}

fn wait_for_delay(shot: &Shot) {
    let ms = shot.options.delay_ms;
    if ms > 0 {
        std::thread::sleep(Duration::from_millis(u64::from(ms)));
    }
}

fn take(shot: &Shot, backend: &dyn CaptureBackend) -> Result<Capture, CliError> {
    let mode = resolve(&shot.target, backend)?;
    Ok(backend.capture(&mode, &shot.options)?)
}

fn resolve(target: &Target, backend: &dyn CaptureBackend) -> Result<CaptureMode, CaptureError> {
    match target {
        Target::Mode(mode) => Ok(*mode),
        Target::Monitor(id) => backend
            .monitors()?
            .into_iter()
            .find(|m| m.id == *id)
            .map(|m| CaptureMode::Region(m.rect))
            .ok_or(CaptureError::NoSuchMonitor(*id)),
    }
}
