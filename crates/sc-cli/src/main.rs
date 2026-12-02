use clap::Parser;
use sc_cli::args::Args;
use sc_cli::clipboard::SystemClipboard;
use sc_cli::{Env, clock, run};
use sc_core::capture::default_backend;
use sc_core::settings::Settings;
use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = Args::parse();
    let mut env = Env {
        now: clock::now(),
        stdin: &mut io::stdin().lock(),
        stdout: &mut io::stdout().lock(),
        stderr: &mut io::stderr().lock(),
    };
    let result = run(
        &args,
        &Settings::load(),
        default_backend().as_ref(),
        &SystemClipboard,
        &mut env,
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("speccraft: {err}");
            ExitCode::from(err.exit_code())
        }
    }
}
