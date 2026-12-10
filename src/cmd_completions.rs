//! Shell completion generator for `ouro completions <shell>` (`CI-004`, E260).

use std::io::Write;

use clap::CommandFactory;
use clap_complete::Shell;

use crate::cli::{Cli, ShellArg};
use crate::error::{ExitCode, OuroCliError, write_all_safe};

/// Generate a completion script for `shell` and write it to `out` without touching display,
/// D-Bus, network, or user configuration.
///
/// ```
/// use ouro_cli::cli::ShellArg;
/// use ouro_cli::cmd_completions;
/// use ouro_cli::error::ExitCode;
///
/// let mut out = Vec::new();
/// let code = cmd_completions::run(ShellArg::Bash, &mut out).expect("completions");
/// assert_eq!(code, ExitCode::OK);
/// assert!(String::from_utf8(out).expect("utf8").contains("ouro"));
/// ```
pub fn run(shell: ShellArg, out: &mut dyn Write) -> Result<ExitCode, OuroCliError> {
    let target = match shell {
        ShellArg::Bash => Shell::Bash,
        ShellArg::Zsh => Shell::Zsh,
        ShellArg::Fish => Shell::Fish,
        ShellArg::Powershell => Shell::PowerShell,
    };
    let mut cmd = Cli::command();
    let mut buf = Vec::new();
    clap_complete::generate(target, &mut cmd, "ouro", &mut buf);
    write_all_safe(out, &buf)?;
    Ok(ExitCode::OK)
}
