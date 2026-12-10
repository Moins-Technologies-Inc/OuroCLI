//! Shared exit codes, typed error mapping, and `BrokenPipe`-safe writers (`CORE-003`).

use std::io::{self, Write};

use ouro_config::ConfigError;
use ouro_config::fs::FsError;
use ouro_ipc::IpcError;
use ouro_privileged_client::{ClientError, Privileged1Error};
use ouro_render::error::{RenderError, RenderErrorKind};
use thiserror::Error;

/// Process exit code shared across all `ouro` subcommands (`CORE-003` section 1).
///
/// - `0`: success
/// - `1`: validation or command failure
/// - `2`: CLI usage error
/// - `3`: filesystem I/O, permission, or symlink refusal
/// - `4`: concurrent write conflict (fingerprint CAS)
/// - `5`: newer-than-binary configuration schema version
/// - `6`: untrusted or missing System-trust configuration (`Trust::System` / `NoSystemProfile`)
/// - `75`: backing service not responding (`EX_TEMPFAIL`)
pub use ouro_config::cli::ExitCode;

/// Typed error returned by `ouro-cli` subcommand dispatchers.
///
/// ```
/// use ouro_cli::error::{ExitCode, OuroCliError};
///
/// let err = OuroCliError::Usage("bad argument".to_owned());
/// assert_eq!(err.exit_code(), ExitCode::USAGE);
/// ```
#[derive(Debug, Error)]
pub enum OuroCliError {
    /// Error from `ouro_config::cli`.
    #[error("{0}")]
    Config(#[from] ouro_config::cli::CliError),
    /// Error constructing the `ouro-config` registry.
    #[error("{0}")]
    ConfigRegistry(#[from] ConfigError),
    /// Error from `ouro_render::cli`.
    #[error("{0}")]
    Render(#[from] RenderError),
    /// Error opening the `ouro-render` configuration store.
    #[error("{0}")]
    RenderConfig(#[from] ouro_config_render::ConfigError),
    /// Error from `ouro_theme::cli`.
    #[error("{0}")]
    Theme(#[from] ouro_theme::cli::CliError),
    /// Error from `ouro-gpu` host detection or decision file read.
    #[error("{0}")]
    Gpu(#[from] ouro_gpu::GpuError),
    /// Error from `ouro-privileged-client` read-only D-Bus calls.
    #[error("{0}")]
    Privileged(#[from] ClientError),
    /// Error from `ouro-ipc` D-Bus calls (`Debug1`).
    #[error("{0}")]
    Ipc(#[from] IpcError),
    /// Error obtaining the `ouro-runtime` executor handle.
    #[error("{0}")]
    Runtime(#[from] ouro_runtime::ExecError),
    /// Error serialising JSON output.
    #[error("JSON formatting error: {0}")]
    Json(#[from] serde_json::Error),
    /// Invalid CLI usage or parameter syntax.
    #[error("{0}")]
    Usage(String),
    /// Output stream I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
}

impl OuroCliError {
    /// Map this error to the shared `ouro` CLI [`ExitCode`].
    ///
    /// ```
    /// use ouro_cli::error::{ExitCode, OuroCliError};
    ///
    /// assert_eq!(
    ///     OuroCliError::Config(ouro_config::cli::CliError::ServiceUnavailable).exit_code(),
    ///     ExitCode::TEMPFAIL
    /// );
    /// ```
    #[must_use]
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Self::Config(err) => err.exit_code(),
            Self::ConfigRegistry(err) => config_error_exit_code(err),
            Self::Render(err) => render_error_exit_code(err),
            Self::RenderConfig(err) => render_config_error_exit_code(err),
            Self::Theme(err) => theme_error_exit_code(err),
            Self::Gpu(_) => ExitCode::IO,
            Self::Privileged(err) => privileged_error_exit_code(err),
            Self::Ipc(err) => ipc_error_exit_code(err),
            Self::Runtime(_) => ExitCode::TEMPFAIL,
            Self::Json(_) | Self::Io(_) => ExitCode::IO,
            Self::Usage(_) => ExitCode::USAGE,
        }
    }
}

/// Map an [`ouro_config::ConfigError`] to the shared [`ExitCode`].
#[must_use]
pub fn config_error_exit_code(err: &ConfigError) -> ExitCode {
    match err {
        ConfigError::Untrusted { .. } | ConfigError::MissingLayerTarget { .. } => {
            ExitCode::UNTRUSTED
        }
        ConfigError::NewerVersion { .. } => ExitCode::NEWER_VERSION,
        ConfigError::Conflict { .. } | ConfigError::Changed { .. } => ExitCode::CONFLICT,
        ConfigError::InvalidKeyPath { .. }
        | ConfigError::InvalidAppName { .. }
        | ConfigError::InvalidNamespace { .. }
        | ConfigError::DuplicateNamespace { .. } => ExitCode::USAGE,
        ConfigError::ReadOnlyTrust { .. }
        | ConfigError::NoWritableDir { .. }
        | ConfigError::Io { .. } => ExitCode::IO,
        ConfigError::Fs(fs_err) => match fs_err {
            FsError::Conflict { .. } | FsError::Exists { .. } => ExitCode::CONFLICT,
            _ => ExitCode::IO,
        },
        ConfigError::Parse { .. }
        | ConfigError::Deserialize { .. }
        | ConfigError::Validation { .. }
        | ConfigError::StrictUnknownKey { .. }
        | ConfigError::Migration { .. }
        | ConfigError::Defaults { .. }
        | ConfigError::InvalidSecretRef
        | ConfigError::UnknownKey { .. }
        | ConfigError::UnknownNamespace { .. }
        | ConfigError::RepairRefused { .. } => ExitCode::VALIDATION,
    }
}

fn render_error_exit_code(err: &RenderError) -> ExitCode {
    let mut cur = std::error::Error::source(err);
    while let Some(src) = cur {
        if let Some(cfg_err) = src.downcast_ref::<ouro_config_render::ConfigError>() {
            return render_config_error_exit_code(cfg_err);
        }
        cur = src.source();
    }
    match err.kind() {
        RenderErrorKind::InvalidArgument | RenderErrorKind::UnknownLook => ExitCode::VALIDATION,
        RenderErrorKind::Io | RenderErrorKind::Poisoned => ExitCode::IO,
        RenderErrorKind::Config => ExitCode::VALIDATION,
        RenderErrorKind::GpuValidation
        | RenderErrorKind::GpuOutOfMemory
        | RenderErrorKind::GpuInternal => ExitCode::VALIDATION,
    }
}

fn render_config_error_exit_code(err: &ouro_config_render::ConfigError) -> ExitCode {
    match err {
        ouro_config_render::ConfigError::Untrusted { .. }
        | ouro_config_render::ConfigError::MissingLayerTarget { .. } => ExitCode::UNTRUSTED,
        ouro_config_render::ConfigError::NewerVersion { .. } => ExitCode::NEWER_VERSION,
        ouro_config_render::ConfigError::Conflict { .. }
        | ouro_config_render::ConfigError::Changed { .. } => ExitCode::CONFLICT,
        ouro_config_render::ConfigError::InvalidKeyPath { .. }
        | ouro_config_render::ConfigError::InvalidAppName { .. }
        | ouro_config_render::ConfigError::InvalidNamespace { .. }
        | ouro_config_render::ConfigError::DuplicateNamespace { .. } => ExitCode::USAGE,
        ouro_config_render::ConfigError::ReadOnlyTrust { .. }
        | ouro_config_render::ConfigError::NoWritableDir { .. }
        | ouro_config_render::ConfigError::Io { .. } => ExitCode::IO,
        ouro_config_render::ConfigError::Fs(fs_err) => match fs_err {
            ouro_config_render::fs::FsError::Conflict { .. }
            | ouro_config_render::fs::FsError::Exists { .. } => ExitCode::CONFLICT,
            _ => ExitCode::IO,
        },
        _ => ExitCode::VALIDATION,
    }
}

fn theme_error_exit_code(err: &ouro_theme::cli::CliError) -> ExitCode {
    match err {
        ouro_theme::cli::CliError::Io { .. } | ouro_theme::cli::CliError::Export { .. } => {
            ExitCode::IO
        }
        ouro_theme::cli::CliError::Config { source, .. } => render_config_error_exit_code(source),
        ouro_theme::cli::CliError::Theme { .. }
        | ouro_theme::cli::CliError::UnknownToken { .. } => ExitCode::VALIDATION,
    }
}

/// Map an [`ouro_ipc::IpcError`] to the shared [`ExitCode`].
#[must_use]
pub fn ipc_error_exit_code(err: &IpcError) -> ExitCode {
    match err {
        IpcError::Unavailable { .. }
        | IpcError::ServiceUnknown { .. }
        | IpcError::Timeout { .. }
        | IpcError::Runtime { .. } => ExitCode::TEMPFAIL,
        IpcError::InvalidTarget { .. } => ExitCode::USAGE,
        IpcError::Denied { .. }
        | IpcError::NeedsInteraction { .. }
        | IpcError::NotAuthorized { .. }
        | IpcError::ActivationRefused { .. }
        | IpcError::ForwardedPrivileged { .. }
        | IpcError::Io { .. }
        | IpcError::Limits { .. }
        | IpcError::NameExists { .. }
        | IpcError::VersionMismatch { .. }
        | IpcError::BadReply { .. }
        | IpcError::Reentrant { .. }
        | IpcError::R19Conflict { .. }
        | IpcError::Protocol { .. }
        | IpcError::Remote { .. } => ExitCode::IO,
    }
}

/// Map an [`ouro_privileged_client::ClientError`] to the shared [`ExitCode`].
#[must_use]
pub fn privileged_error_exit_code(err: &ClientError) -> ExitCode {
    match err {
        ClientError::NotRunning => ExitCode::TEMPFAIL,
        ClientError::Transport { source, .. } => ipc_error_exit_code(source),
        ClientError::Helper(pe) => match pe {
            Privileged1Error::UnknownRecipe
            | Privileged1Error::BadRequest
            | Privileged1Error::TooLarge => ExitCode::USAGE,
            Privileged1Error::Busy
            | Privileged1Error::AuthServiceLost
            | Privileged1Error::AuthTimeout => ExitCode::TEMPFAIL,
            Privileged1Error::ConfigUntrusted
            | Privileged1Error::StoreUnsafe
            | Privileged1Error::ModuleUntrusted => ExitCode::UNTRUSTED,
            Privileged1Error::NotAuthorized
            | Privileged1Error::AuthDismissed
            | Privileged1Error::InteractiveAuthorizationRequired
            | Privileged1Error::NoAuthAgent
            | Privileged1Error::ClientNotAllowed
            | Privileged1Error::AgentCaller => ExitCode::IO,
            _ => ExitCode::VALIDATION,
        },
        ClientError::Mint(_) => ExitCode::VALIDATION,
        ClientError::R19Conflict { .. } | ClientError::Protocol { .. } => ExitCode::IO,
    }
}

/// Write `bytes` to `out`, treating [`io::ErrorKind::BrokenPipe`] as `Ok(())` so piping `ouro`
/// into tools like `head` never panics or returns a spurious error.
///
/// ```
/// use ouro_cli::error::write_all_safe;
///
/// let mut buf = Vec::new();
/// write_all_safe(&mut buf, b"ok\n").expect("write");
/// assert_eq!(buf, b"ok\n");
/// ```
pub fn write_all_safe(out: &mut dyn Write, bytes: &[u8]) -> io::Result<()> {
    match out.write_all(bytes) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(err) => Err(err),
    }
}

/// Write UTF-8 text `s` to `out`, swallowing [`io::ErrorKind::BrokenPipe`].
pub fn write_str_safe(out: &mut dyn Write, s: &str) -> io::Result<()> {
    write_all_safe(out, s.as_bytes())
}

/// Write `line` followed by `'\n'` to `out`, swallowing [`io::ErrorKind::BrokenPipe`].
pub fn write_line_safe(out: &mut dyn Write, line: &str) -> io::Result<()> {
    write_all_safe(out, line.as_bytes())?;
    write_all_safe(out, b"\n")
}

/// Flush `out`, treating [`io::ErrorKind::BrokenPipe`] as `Ok(())`.
pub fn flush_safe(out: &mut dyn Write) -> io::Result<()> {
    match out.flush() {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(err) => Err(err),
    }
}

/// Walk the full [`std::error::Error::source`] chain and return `true` if any error in the chain
/// is an [`io::Error`] with [`io::ErrorKind::BrokenPipe`].
///
/// ```
/// use std::io;
/// use ouro_cli::error::{OuroCliError, is_broken_pipe_chain};
///
/// let err = OuroCliError::Io(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
/// assert!(is_broken_pipe_chain(&err));
/// ```
#[must_use]
pub fn is_broken_pipe_chain(err: &(dyn std::error::Error + 'static)) -> bool {
    let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(err);
    while let Some(node) = cur {
        if let Some(io_err) = node.downcast_ref::<io::Error>()
            && io_err.kind() == io::ErrorKind::BrokenPipe
        {
            return true;
        }
        cur = node.source();
    }
    false
}
