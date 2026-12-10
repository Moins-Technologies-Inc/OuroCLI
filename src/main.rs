//! Entrypoint for the `ouro` CLI binary (`CORE-003b`, `CI-004`).

#![forbid(unsafe_code)]
#![doc(test(attr(forbid(unsafe_code))))]

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

use ouro_cli::ParseOutcome;
use ouro_cli::error::{ExitCode as CliExitCode, is_broken_pipe_chain};
use ouro_runtime::{AppKind, main_init};

fn map_top_level_io_err(io_err: &std::io::Error, err: &mut dyn Write) -> ExitCode {
    if io_err.kind() == std::io::ErrorKind::BrokenPipe || is_broken_pipe_chain(io_err) {
        return ExitCode::from(CliExitCode::OK.code());
    }
    let _ = writeln!(err, "error: {io_err}");
    ExitCode::from(CliExitCode::IO.code())
}

fn main() -> anyhow::Result<ExitCode> {
    let args: Vec<OsString> = std::env::args_os().collect();
    let mut out = std::io::stdout().lock();
    let mut err = std::io::stderr().lock();

    // Parse CLI before runtime init so all `--help` (including subcommands), `--version`,
    // usage errors, and `completions` exit immediately with zero runtime threads or stderr logs.
    let parsed = match ouro_cli::parse_or_run_fast_path(&args, &mut out, &mut err) {
        Ok(ParseOutcome::Immediate(code)) => return Ok(ExitCode::from(code.code())),
        Ok(ParseOutcome::Command(cli)) => cli,
        Err(io_err) => return Ok(map_top_level_io_err(&io_err, &mut err)),
    };

    let rt = main_init!(AppKind::Cli)?;
    let code = match ouro_cli::run_parsed(&parsed, &mut out, &mut err) {
        Ok(code) => ExitCode::from(code.code()),
        Err(io_err) => map_top_level_io_err(&io_err, &mut err),
    };
    let _ = rt.shutdown();
    Ok(code)
}
