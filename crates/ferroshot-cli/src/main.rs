use clap::Parser;
use ferroshot_cli::args::Args;
use ferroshot_cli::clipboard::SystemClipboard;
use ferroshot_cli::{Env, clock, run};
use ferroshot_core::capture::default_backend;
use ferroshot_core::settings::Settings;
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
            eprintln!("ferroshot: {err}");
            ExitCode::from(err.exit_code())
        }
    }
}
