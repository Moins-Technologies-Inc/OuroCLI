//! Entrypoint for the `ouro` CLI binary (`CORE-003b`, `CI-004`).

#![forbid(unsafe_code)]
#![doc(test(attr(forbid(unsafe_code))))]

use std::ffi::OsString;
use std::process::ExitCode;

use ouro_runtime::{AppKind, main_init};

fn main() -> anyhow::Result<ExitCode> {
    let args: Vec<OsString> = std::env::args_os().collect();
    let mut out = std::io::stdout().lock();
    let mut err = std::io::stderr().lock();

    // Fast path for `completions`, `--help`, and `--version`: zero runtime threads,
    // zero D-Bus, zero display, zero config touch (CI-004 / E260).
    if ouro_cli::is_fast_path_argv(&args) {
        let code = ouro_cli::run_argv(&args, &mut out, &mut err)?;
        return Ok(ExitCode::from(code.code()));
    }

    let rt = main_init!(AppKind::Cli)?;
    let code = ouro_cli::run_argv(&args, &mut out, &mut err)?;
    let _ = rt.shutdown();
    Ok(ExitCode::from(code.code()))
}
