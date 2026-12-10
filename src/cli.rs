//! `clap` argument definitions for the `ouro` CLI binary (`CORE-003b`, `CI-004`).

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use ouro_config::{Layer, WritableLayer};
use ouro_theme::CssDialect;

/// Top-level `ouro` CLI parser.
///
/// ```
/// use clap::Parser;
/// use ouro_cli::cli::{Cli, Command};
///
/// let parsed = Cli::try_parse_from(["ouro", "paths"]).expect("parse");
/// assert!(matches!(parsed.command, Command::Paths(_)));
/// ```
#[derive(Debug, Parser)]
#[command(
    name = "ouro",
    version,
    about = "OuroCore command-line interface",
    propagate_version = false,
    arg_required_else_help = false
)]
pub struct Cli {
    /// Subcommand to execute.
    #[command(subcommand)]
    pub command: Command,
}

/// Top-level subcommands of `ouro`.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Read, edit, validate, and inspect OuroCore configuration.
    Config(ConfigArgs),
    /// Print configuration search paths (alias of `ouro config paths`).
    Paths(PathsArgs),
    /// Inspect GPU-free render status or set `render.look`.
    Render(RenderArgs),
    /// Inspect, validate, and export OuroCore themes.
    Theme(ThemeArgs),
    /// Inspect switchable GPU host status and cached decision (zero Vulkan/D-Bus).
    Gpu(GpuArgs),
    /// Read-only privileged helper inspection over D-Bus.
    Priv(PrivArgs),
    /// Session-bus runtime debugging (`tech.moins.Ouro.Debug1`).
    Debug(DebugArgs),
    /// Generate shell completion script on stdout and exit immediately.
    Completions(CompletionsArgs),
}

/// Arguments for `ouro config`.
#[derive(Debug, Args)]
pub struct ConfigArgs {
    /// Configuration subcommand.
    #[command(subcommand)]
    pub command: ConfigCommand,
}

/// Layer filter for `ouro config get --layer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LayerArg {
    /// Compiled defaults.
    Defaults,
    /// Active preset layer.
    Preset,
    /// Active profile layer.
    Profile,
    /// Host-specific layer.
    Host,
    /// System layer (`/etc/ouro`).
    System,
    /// User layer (`$XDG_CONFIG_HOME/ouro`).
    User,
    /// Runtime layer (`$XDG_RUNTIME_DIR/ouro` and environment overrides).
    Runtime,
}

impl From<LayerArg> for Layer {
    fn from(value: LayerArg) -> Self {
        match value {
            LayerArg::Defaults => Self::Defaults,
            LayerArg::Preset => Self::Preset,
            LayerArg::Profile => Self::Profile,
            LayerArg::Host => Self::Host,
            LayerArg::System => Self::System,
            LayerArg::User => Self::User,
            LayerArg::Runtime => Self::Runtime,
        }
    }
}

/// Writable layer selector for `set`, `unset`, `edit`, and `repair`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum WritableLayerArg {
    /// User configuration layer (`$XDG_CONFIG_HOME/ouro/config.toml`).
    User,
    /// Host-specific user configuration layer.
    Host,
    /// Runtime configuration layer (`$XDG_RUNTIME_DIR/ouro/runtime.toml`).
    Runtime,
}

impl From<WritableLayerArg> for WritableLayer {
    fn from(value: WritableLayerArg) -> Self {
        match value {
            WritableLayerArg::User => Self::User,
            WritableLayerArg::Host => Self::Host,
            WritableLayerArg::Runtime => Self::Runtime,
        }
    }
}

/// Subcommands of `ouro config`.
#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Print the effective value of `key`, or its contribution in a single `--layer`.
    Get {
        /// Full dotted key path (e.g. `ipc.method_timeout_ms`).
        key: String,
        /// Optional single layer filter.
        #[arg(long, value_enum)]
        layer: Option<LayerArg>,
        /// Emit JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Set `key` to `value` atomically with `ConflictPolicy::Report`.
    Set {
        /// Full dotted key path.
        key: String,
        /// TOML literal or schema-guided bare string.
        value: String,
        /// Target writable layer.
        #[arg(long, value_enum, default_value_t = WritableLayerArg::User)]
        layer: WritableLayerArg,
        /// Validate and print diff without writing to disk.
        #[arg(long)]
        dry_run: bool,
    },
    /// Remove `key` from a writable layer.
    Unset {
        /// Full dotted key path.
        key: String,
        /// Target writable layer.
        #[arg(long, value_enum, default_value_t = WritableLayerArg::User)]
        layer: WritableLayerArg,
    },
    /// Print provenance, shadowed values, metadata, and docs for `key`.
    Explain {
        /// Full dotted key path.
        key: String,
        /// Reveal values of sensitive keys.
        #[arg(long)]
        show_sensitive: bool,
    },
    /// List effective configuration entries.
    List {
        /// Optional key-path prefix filter.
        prefix: Option<String>,
        /// Show only keys whose effective value differs from defaults.
        #[arg(long)]
        changed: bool,
    },
    /// Validate configuration files.
    Validate {
        /// Treat unknown keys as validation failures.
        #[arg(long)]
        strict: bool,
        /// Validate in `Trust::System` mode.
        #[arg(long)]
        system: bool,
    },
    /// Emit draft-07 JSON Schema for registered namespaces.
    Schema {
        /// Optional namespace filters (empty emits all registered sections).
        namespaces: Vec<String>,
        /// Optional file path to write the schema to.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Preview or write schema migrations back to writable User-trust files.
    Migrate {
        /// Write migrated files with `.bak-<unix>` backups.
        #[arg(long)]
        write: bool,
    },
    /// Edit a writable layer in `$VISUAL`/`$EDITOR` with validation before atomic replace.
    Edit {
        /// Target writable layer.
        #[arg(long, value_enum, default_value_t = WritableLayerArg::User)]
        layer: WritableLayerArg,
    },
    /// Repair a broken writable configuration layer (diff, backup, regenerate).
    Repair {
        /// Target writable layer.
        #[arg(long, value_enum, default_value_t = WritableLayerArg::User)]
        layer: WritableLayerArg,
        /// Skip interactive confirmation prompt.
        #[arg(long)]
        yes: bool,
    },
    /// Reload configuration from disk.
    Reload,
    /// Print configuration search paths.
    Paths(PathsArgs),
}

/// Arguments for `ouro paths` and `ouro config paths`.
#[derive(Debug, Args)]
pub struct PathsArgs {
    /// Inspect `Trust::System` search paths.
    #[arg(long)]
    pub system: bool,
}

/// Arguments for `ouro render`.
#[derive(Debug, Args)]
pub struct RenderArgs {
    /// Render subcommand.
    #[command(subcommand)]
    pub command: RenderCommand,
}

/// Subcommands of `ouro render` (GPU-free).
#[derive(Debug, Subcommand)]
pub enum RenderCommand {
    /// Print configured/effective looks, safe mode, env overrides, and GPU summary.
    Status,
    /// Set `render.look` to `<id>` (`solid` or `liquid-glass`).
    Look {
        /// Kebab-case look identifier.
        id: String,
    },
}

/// Arguments for `ouro theme`.
#[derive(Debug, Args)]
pub struct ThemeArgs {
    /// Theme subcommand.
    #[command(subcommand)]
    pub command: ThemeCommand,
}

/// CSS dialect selector for `ouro theme export-css`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CssDialectArg {
    /// GTK 4 `:root` custom properties.
    Gtk4,
    /// GTK 3 `@define-color` declarations.
    Gtk3,
}

impl From<CssDialectArg> for CssDialect {
    fn from(value: CssDialectArg) -> Self {
        match value {
            CssDialectArg::Gtk4 => Self::Gtk4,
            CssDialectArg::Gtk3 => Self::Gtk3,
        }
    }
}

/// Subcommands of `ouro theme`.
#[derive(Debug, Subcommand)]
pub enum ThemeCommand {
    /// List available themes across user, system, and embedded sources.
    List,
    /// Print resolved tokens with their origin, optionally filtered to one token.
    Show {
        /// Optional dotted token name (e.g. `color.text`).
        token: Option<String>,
    },
    /// Parse, migrate, resolve, and run a WCAG contrast report.
    Check {
        /// Optional theme name (defaults to configured `theme.name`).
        name: Option<String>,
    },
    /// Export deterministic CSS to stdout or atomically to `--out`.
    ExportCss {
        /// Target CSS dialect.
        #[arg(long, value_enum, default_value_t = CssDialectArg::Gtk4)]
        dialect: CssDialectArg,
        /// Optional output file path.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Allow replacing a foreign file after confirmation and backup.
        #[arg(long)]
        force: bool,
    },
    /// Print the full token catalogue.
    Tokens,
}

/// Arguments for `ouro gpu`.
#[derive(Debug, Args)]
pub struct GpuArgs {
    /// GPU subcommand.
    #[command(subcommand)]
    pub command: GpuCommand,
}

/// Subcommands of `ouro gpu`.
#[derive(Debug, Subcommand)]
pub enum GpuCommand {
    /// Print switchable-host sysfs detection and cached decision file (no Vulkan/D-Bus).
    Status {
        /// Emit JSON output.
        #[arg(long)]
        json: bool,
    },
}

/// Arguments for `ouro priv` (strictly read-only; never `apply`, `rollback`, or `--local`).
#[derive(Debug, Args)]
pub struct PrivArgs {
    /// Read-only privileged helper subcommand.
    #[command(subcommand)]
    pub command: PrivCommand,
}

/// Read-only subcommands of `ouro priv` (`CORE-009d`, ruling R17).
#[derive(Debug, Subcommand)]
pub enum PrivCommand {
    /// Query helper status for a recipe.
    Status {
        /// Recipe identifier.
        recipe: String,
        /// Emit JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Fetch recipe instructions for a topic from the helper.
    Instructions {
        /// Recipe identifier.
        recipe: String,
        /// Instruction topic.
        topic: String,
    },
    /// Request a read-only dry-run plan from the helper.
    Plan {
        /// Recipe identifier.
        recipe: String,
        /// Optional `key=value` parameters.
        params: Vec<String>,
        /// Emit JSON output.
        #[arg(long)]
        json: bool,
    },
    /// List recorded privileged transactions.
    Transactions {
        /// Emit JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Inspect status of a privileged job by ID.
    Job {
        /// Job identifier.
        id: String,
        /// Emit JSON output.
        #[arg(long)]
        json: bool,
    },
}

/// Arguments for `ouro debug`.
#[derive(Debug, Args)]
pub struct DebugArgs {
    /// Debug subcommand.
    #[command(subcommand)]
    pub command: DebugCommand,
}

/// Subcommands of `ouro debug` (`tech.moins.Ouro.Debug1`).
#[derive(Debug, Subcommand)]
pub enum DebugCommand {
    /// Read or update the live tracing filter on a running Ouro process.
    LogFilter {
        /// Session D-Bus well-known or unique bus name (e.g. `tech.moins.Ouro.ControlCenter`).
        target: String,
        /// Optional new filter directive; omit to read the current filter.
        filter: Option<String>,
    },
    /// Fetch span timing rows from a running Ouro process.
    Timing {
        /// Session D-Bus well-known or unique bus name.
        target: String,
        /// Emit JSON output.
        #[arg(long)]
        json: bool,
    },
}

/// Arguments for `ouro completions <shell>` (`CI-004`, E260).
#[derive(Debug, Args)]
pub struct CompletionsArgs {
    /// Target shell for completion script generation.
    #[arg(value_enum)]
    pub shell: ShellArg,
}

/// Supported shells for `ouro completions` (`CI-004`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ShellArg {
    /// Bourne-Again SHell (`bash`).
    Bash,
    /// Z shell (`zsh`).
    Zsh,
    /// Friendly Interactive SHell (`fish`).
    Fish,
    /// PowerShell (`powershell`).
    Powershell,
}
