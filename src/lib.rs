//! The `ouro` command-line binary library surface (`CORE-003b`, `CI-004`).
//!
//! Parses arguments with `clap` and dispatches to the owning library CLI modules (`ouro-config`,
//! `ouro-render`, `ouro-theme`, `ouro-gpu`, `ouro-privileged-client`, `ouro-ipc`, and
//! `clap_complete`) while sharing the unified `ouro` exit-code table (`0`, `1`, `2`, `3`, `4`,
//! `5`, `6`, `75`) and linking zero `iced`, `wgpu`, or Wayland crates.

#![forbid(unsafe_code)]
#![doc(test(attr(forbid(unsafe_code))))]

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
compile_error!("ouro-cli targets x86_64-unknown-linux-gnu only (owner rule Q6)");

pub mod cli;
pub mod cmd_completions;
pub mod cmd_config;
pub mod cmd_debug;
pub mod cmd_gpu;
pub mod cmd_priv;
pub mod cmd_render;
pub mod cmd_theme;
pub mod error;

use std::ffi::OsString;
use std::io::Write;

use clap::Parser;
use clap::error::ErrorKind;

use crate::cli::{Cli, Command};
use crate::error::{
    ExitCode, OuroCliError, flush_safe, is_broken_pipe_chain, write_line_safe, write_str_safe,
};

/// Result of parsing `argv` prior to runtime initialization.
#[derive(Debug)]
pub enum ParseOutcome {
    /// Parsed command that requires `ouro_runtime::main_init!(AppKind::Cli)`.
    Command(Cli),
    /// Handled immediately without runtime initialization (`--help`, subcommand `--help`,
    /// `--version`, clap usage error, or `ouro completions <shell>`).
    Immediate(ExitCode),
}

/// Parse `argv` and immediately handle `--help` (including subcommand `--help`), `--version`,
/// clap usage errors, and `ouro completions <shell>` with zero runtime initialization or logging.
///
/// ```
/// use ouro_cli::{ParseOutcome, parse_or_run_fast_path};
/// use ouro_cli::error::ExitCode;
///
/// let mut out = Vec::new();
/// let mut err = Vec::new();
/// let outcome = parse_or_run_fast_path(["ouro", "priv", "--help"], &mut out, &mut err).expect("ok");
/// assert!(matches!(outcome, ParseOutcome::Immediate(ExitCode::OK)));
/// assert!(err.is_empty());
/// ```
pub fn parse_or_run_fast_path<I, T>(
    argv: I,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> std::io::Result<ParseOutcome>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let parsed = match Cli::try_parse_from(argv) {
        Ok(cli) => cli,
        Err(clap_err) => {
            return match clap_err.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    write_str_safe(out, &clap_err.to_string())?;
                    flush_safe(out)?;
                    Ok(ParseOutcome::Immediate(ExitCode::OK))
                }
                _ => {
                    write_str_safe(err, &clap_err.to_string())?;
                    flush_safe(err)?;
                    Ok(ParseOutcome::Immediate(ExitCode::USAGE))
                }
            };
        }
    };

    if let Command::Completions(args) = &parsed.command {
        match cmd_completions::run(args.shell, out) {
            Ok(code) => {
                flush_safe(out)?;
                return Ok(ParseOutcome::Immediate(code));
            }
            Err(cli_err) => {
                if is_broken_pipe_chain(&cli_err) {
                    return Ok(ParseOutcome::Immediate(ExitCode::OK));
                }
                write_line_safe(err, &format!("error: {cli_err}"))?;
                return Ok(ParseOutcome::Immediate(cli_err.exit_code()));
            }
        }
    }

    Ok(ParseOutcome::Command(parsed))
}

/// Execute an already-parsed [`Cli`] command after runtime initialization.
pub fn run_parsed(
    parsed: &Cli,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> std::io::Result<ExitCode> {
    match dispatch(&parsed.command, out) {
        Ok(code) => {
            if code == ExitCode::OK {
                flush_safe(out)?;
            }
            Ok(code)
        }
        Err(cli_err) => {
            if is_broken_pipe_chain(&cli_err) {
                return Ok(ExitCode::OK);
            }
            ouro_runtime::error::report(&cli_err);
            write_line_safe(err, &format!("error: {cli_err}"))?;
            Ok(cli_err.exit_code())
        }
    }
}

/// Parse `argv`, dispatch the selected subcommand, and return the shared [`ExitCode`].
///
/// - `--help` / `-h` / `--version` / `-V` write to `out` and return [`ExitCode::OK`] (`0`).
/// - Usage errors write to `err` and return [`ExitCode::USAGE`] (`2`).
/// - Subcommand errors report via `ouro_runtime::error::report`, write to `err`, and return the
///   mapped [`ExitCode`].
/// - [`std::io::ErrorKind::BrokenPipe`] anywhere in the error chain or on flush is treated as
///   clean exit (`Ok`) with zero stderr output.
///
/// ```
/// use ouro_cli::error::ExitCode;
/// use ouro_cli::run_argv;
///
/// let mut out = Vec::new();
/// let mut err = Vec::new();
/// let code = run_argv(["ouro", "--version"], &mut out, &mut err).expect("run");
/// assert_eq!(code, ExitCode::OK);
/// assert!(String::from_utf8(out).expect("utf8").contains("ouro"));
/// assert!(err.is_empty());
/// ```
pub fn run_argv<I, T>(
    argv: I,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> std::io::Result<ExitCode>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    match parse_or_run_fast_path(argv, out, err)? {
        ParseOutcome::Immediate(code) => Ok(code),
        ParseOutcome::Command(cli) => run_parsed(&cli, out, err),
    }
}

/// Returns `true` when `argv` invokes `ouro completions ...`, any `--help`/`--version`, or a
/// clap usage error so `main` can bypass runtime/D-Bus/config initialization and emit output
/// with zero side effects (`CI-004`, E260).
///
/// ```
/// use ouro_cli::is_fast_path_argv;
///
/// assert!(is_fast_path_argv(["ouro", "completions", "bash"]));
/// assert!(is_fast_path_argv(["ouro", "--help"]));
/// assert!(is_fast_path_argv(["ouro", "priv", "--help"]));
/// assert!(!is_fast_path_argv(["ouro", "config", "get", "config.strict"]));
/// ```
pub fn is_fast_path_argv<I, T>(argv: I) -> bool
where
    I: IntoIterator<Item = T>,
    T: Into<OsString>,
{
    let owned: Vec<OsString> = argv.into_iter().map(Into::into).collect();
    match Cli::try_parse_from(&owned) {
        Ok(cli) => matches!(cli.command, Command::Completions(_)),
        Err(_) => true,
    }
}

fn dispatch(command: &Command, out: &mut dyn Write) -> Result<ExitCode, OuroCliError> {
    match command {
        Command::Config(args) => cmd_config::run(args, out),
        Command::Paths(args) => cmd_config::run_paths(args, out),
        Command::Render(args) => cmd_render::run(args, out),
        Command::Theme(args) => cmd_theme::run(args, out),
        Command::Gpu(args) => cmd_gpu::run(args, out),
        Command::Priv(args) => cmd_priv::run(args, out),
        Command::Debug(args) => cmd_debug::run(args, out),
        Command::Completions(args) => cmd_completions::run(args.shell, out),
    }
}
