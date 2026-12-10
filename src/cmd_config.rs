//! Dispatch for `ouro config` and `ouro paths` via `ouro_config::cli` (`CORE-003`).

use std::io::Write;

use ouro_config::cli::{Command as CfgCmd, run as cfg_run};
use ouro_config::{ConfigDirs, OpenOptions, Registry, Store, Trust, app_name};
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

/// Load the effective [`IpcConfig`] from `dirs` in User trust, falling back to
/// [`IpcConfig::default`] on any store open error so a broken user config never blocks
/// `ouro debug` or `ouro priv`.
///
/// ```
/// use ouro_cli::cmd_config::load_ipc_config;
/// use ouro_config::ConfigDirs;
///
/// let cfg = load_ipc_config(ConfigDirs {
///     config_dir: None,
///     share_dir: std::path::PathBuf::from("/nonexistent/share"),
///     etc_dir: std::path::PathBuf::from("/nonexistent/etc"),
///     runtime_dir: None,
///     hostname: None,
///     env: Vec::new(),
///     overrides: Vec::new(),
/// });
/// assert_eq!(*cfg.method_timeout_ms(), 3_000);
/// ```
#[must_use]
pub fn load_ipc_config(dirs: ConfigDirs) -> IpcConfig {
    let Ok(registry) = build_registry() else {
        return IpcConfig::default();
    };
    let opts = OpenOptions::user(app_name!("ouro"), dirs);
    let Ok((store, _warnings)) = Store::open(&opts, &registry) else {
        return IpcConfig::default();
    };
    store
        .get::<IpcConfig>()
        .map(|arc| (*arc).clone())
        .unwrap_or_default()
}

/// Load the effective [`IpcConfig`] from environment-derived [`ConfigDirs`] in User trust,
/// falling back to [`IpcConfig::default`] on error.
#[must_use]
pub fn load_ipc_config_from_env() -> IpcConfig {
    load_ipc_config(ConfigDirs::from_env())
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
