//! `speccraft`: console front end of the screenshot tool.

use clap::Parser;

#[derive(Parser)]
#[command(
    name = "speccraft",
    version,
    about = "Screenshot and annotation tool",
    arg_required_else_help = true
)]
struct Cli {}

fn main() {
    Cli::parse();
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_command_definition_is_consistent() {
        Cli::command().debug_assert();
    }
}
