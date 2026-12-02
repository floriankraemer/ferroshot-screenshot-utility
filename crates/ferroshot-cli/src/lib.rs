//! `ferroshot`: console front end of the screenshot tool. Parse, plan, then execute against injected ports.

pub mod args;
pub mod clipboard;
pub mod clock;
mod deliver;
pub mod error;
mod list;
pub mod plan;
mod shoot;

use args::Args;
use clipboard::ClipboardSink;
use error::CliError;
use ferroshot_core::capture::CaptureBackend;
use ferroshot_core::naming::DateTimeParts;
use ferroshot_core::settings::Settings;
use plan::Plan;
use std::io::{BufRead, Write};

/// Everything a run reads from or writes to besides the screen and the clipboard.
pub struct Env<'a> {
    pub now: DateTimeParts,
    pub stdin: &'a mut dyn BufRead,
    pub stdout: &'a mut dyn Write,
    pub stderr: &'a mut dyn Write,
}

pub fn run(
    args: &Args,
    settings: &Settings,
    backend: &dyn CaptureBackend,
    clipboard: &dyn ClipboardSink,
    env: &mut Env,
) -> Result<(), CliError> {
    match plan::plan(args, settings)? {
        Plan::ListMonitors { json } => list::print(backend, json, env.stdout),
        Plan::Shoot(shot) => shoot::execute(&shot, backend, clipboard, env),
    }
}
