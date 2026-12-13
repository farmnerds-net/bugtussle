//! BugTussle application binary.
//!
//! Milestone T0: the binary exists, reports its version and wires up logging.
//! It opens no window: by the spec's milestone order, no window or renderer
//! code is written until the headless core passes the T2 correctness gate.

use std::io::Write;
use std::process::ExitCode;

use anyhow::{Context, Result, anyhow};

const USAGE: &str = "\
BugTussle, a GPU-rendered terminal emulator

Usage: bugtussle [OPTIONS]

Options:
  -V, --version  Print the version and exit
  -h, --help     Print this help and exit
";

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Run,
    Version,
    Help,
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Command> {
    let mut command = Command::Run;
    for arg in args {
        match arg.as_str() {
            "-V" | "--version" => command = Command::Version,
            "-h" | "--help" => return Ok(Command::Help),
            other => return Err(anyhow!("unknown argument `{other}`; try --help")),
        }
    }
    Ok(command)
}

fn run() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .try_init()
        .map_err(|err| anyhow!("could not start logging: {err}"))?;

    let mut out = std::io::stdout().lock();
    match parse_args(std::env::args().skip(1))? {
        Command::Version => writeln!(out, "bugtussle {}", bugtussle_core::VERSION),
        Command::Help => write!(out, "{USAGE}"),
        Command::Run => {
            tracing::info!(version = bugtussle_core::VERSION, "starting");
            writeln!(
                out,
                "bugtussle {}: no window yet. The headless core comes first (milestones T1 and T2).",
                bugtussle_core::VERSION
            )
        }
    }
    .context("could not write to stdout")
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("bugtussle: {err:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, parse_args};

    fn parse(args: &[&str]) -> anyhow::Result<Command> {
        parse_args(args.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn no_arguments_runs() {
        assert_eq!(parse(&[]).unwrap(), Command::Run);
    }

    #[test]
    fn version_and_help_flags() {
        assert_eq!(parse(&["--version"]).unwrap(), Command::Version);
        assert_eq!(parse(&["-V"]).unwrap(), Command::Version);
        assert_eq!(parse(&["-h"]).unwrap(), Command::Help);
        assert_eq!(parse(&["--version", "--help"]).unwrap(), Command::Help);
    }

    #[test]
    fn unknown_argument_is_an_error() {
        assert!(parse(&["--frobnicate"]).is_err());
    }
}
