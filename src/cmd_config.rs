//! Dispatch for `ouro config` and `ouro paths` via `ouro_config::cli` (`CORE-003`).

use std::io::Write;

use ouro_config::cli::{Command as CfgCmd, run as cfg_run};
use ouro_config::{Registry, Trust};
use ouro_ipc::{AppIpcConfig, IpcConfig};
use ouro_plugin::PluginConfig;

use crate::cli::{ConfigArgs, ConfigCommand, PathsArgs};
use crate::error::{ExitCode, OuroCliError};

/// Build the unified `ouro-config` [`Registry`] for `ouro-cli`, registering all core sections
/// compiled against `ouro-config @ 9034dc7` (`layers`, `config`, `ipc`, `app`, `plugin`).
///
/// ```
/// let registry = ouro_cli::cmd_config::build_registry().expect("registry");
/// assert!(registry.namespaces().any(|ns| ns == "ipc"));
/// assert!(registry.namespaces().any(|ns| ns == "plugin"));
/// ```
pub fn build_registry() -> Result<Registry, ouro_config::ConfigError> {
    Registry::builder()
        .with::<IpcConfig>()
        .with::<AppIpcConfig>()
        .with::<PluginConfig>()
        .build()
}

/// Execute `ouro config <subcommand>`.
pub fn run(args: &ConfigArgs, out: &mut dyn Write) -> Result<ExitCode, OuroCliError> {
    let registry = build_registry()?;
    let cmd = match &args.command {
        ConfigCommand::Get { key, layer, json } => CfgCmd::Get {
            key: key.as_str(),
            layer: layer.map(Into::into),
            json: *json,
        },
        ConfigCommand::Set {
            key,
            value,
            layer,
            dry_run,
        } => CfgCmd::Set {
            key: key.as_str(),
            value: value.as_str(),
            layer: (*layer).into(),
            dry_run: *dry_run,
        },
        ConfigCommand::Unset { key, layer } => CfgCmd::Unset {
            key: key.as_str(),
            layer: (*layer).into(),
        },
        ConfigCommand::Explain {
            key,
            show_sensitive,
        } => CfgCmd::Explain {
            key: key.as_str(),
            show_sensitive: *show_sensitive,
        },
        ConfigCommand::List { prefix, changed } => CfgCmd::List {
            prefix: prefix.as_deref(),
            changed: *changed,
        },
        ConfigCommand::Validate { strict, system } => CfgCmd::Validate {
            strict: *strict,
            trust: if *system { Trust::System } else { Trust::User },
        },
        ConfigCommand::Schema {
            namespaces,
            out: file_out,
        } => CfgCmd::Schema {
            namespaces: namespaces.iter().map(String::as_str).collect(),
            out: file_out.as_deref(),
        },
        ConfigCommand::Migrate { write } => CfgCmd::Migrate { write: *write },
        ConfigCommand::Edit { layer } => CfgCmd::Edit {
            layer: (*layer).into(),
        },
        ConfigCommand::Repair { layer, yes } => CfgCmd::Repair {
            layer: (*layer).into(),
            yes: *yes,
        },
        ConfigCommand::Reload => CfgCmd::Reload,
        ConfigCommand::Paths(paths) => CfgCmd::Paths {
            trust: if paths.system {
                Trust::System
            } else {
                Trust::User
            },
        },
    };
    Ok(cfg_run(cmd, &registry, out)?)
}

/// Execute the top-level `ouro paths` alias of `ouro config paths`.
pub fn run_paths(args: &PathsArgs, out: &mut dyn Write) -> Result<ExitCode, OuroCliError> {
    let registry = build_registry()?;
    let trust = if args.system {
        Trust::System
    } else {
        Trust::User
    };
    Ok(cfg_run(CfgCmd::Paths { trust }, &registry, out)?)
}
