//! Dispatch for `ouro theme` via `ouro_theme::cli` (`CORE-004`).

use std::io::Write;

use ouro_theme::cli::{Command as ThemeCmd, run as theme_run};

use crate::cli::{ThemeArgs, ThemeCommand};
use crate::error::{ExitCode, OuroCliError};

/// Execute `ouro theme <subcommand>`.
pub fn run(args: &ThemeArgs, out: &mut dyn Write) -> Result<ExitCode, OuroCliError> {
    let cmd = match &args.command {
        ThemeCommand::List => ThemeCmd::List,
        ThemeCommand::Show { token } => ThemeCmd::Show {
            token: token.as_deref(),
        },
        ThemeCommand::Check { name } => ThemeCmd::Check {
            name: name.as_deref(),
        },
        ThemeCommand::ExportCss {
            dialect,
            out: target,
            force,
        } => ThemeCmd::ExportCss {
            dialect: (*dialect).into(),
            out: target.as_deref(),
            force: *force,
        },
        ThemeCommand::Tokens => ThemeCmd::Tokens,
    };
    let code = theme_run(cmd, out)?;
    Ok(if code.is_success() {
        ExitCode::OK
    } else {
        ExitCode::VALIDATION
    })
}
