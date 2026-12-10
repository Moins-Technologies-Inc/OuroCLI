# OuroCLI Wiki

`ouro-cli` (`libs/core/cli`, binary `ouro`) is the public core command-line host for OuroCore (`CORE-003b`, `CI-004`). It parses arguments with `clap` and dispatches to the owning core library CLI modules while enforcing a shared exit-code contract and a strictly GPU-free dependency footprint.

## Command overview

| Subcommand | Backing crate | Summary |
|---|---|---|
| `ouro config <verb>` | `ouro-config` | `get`, `set`, `unset`, `explain`, `list`, `validate`, `schema`, `migrate`, `edit`, `repair`, `reload`, `paths` across User and System trust layers. |
| `ouro paths [--system]` | `ouro-config` | Top-level alias for `ouro config paths` (will expand to full location roles once `ouro-locations` / `PKG-B12` ships). |
| `ouro render <status\|look>` | `ouro-render` | GPU-free inspection of configured/effective looks, safe mode, env overrides, and setting `render.look`. |
| `ouro theme <verb>` | `ouro-theme` | `list`, `show [token]`, `check [name]`, `export-css`, and `tokens` catalogue inspection. |
| `ouro gpu status [--json]` | `ouro-gpu` | Switchable-GPU sysfs host probe and cached decision output with zero Vulkan or D-Bus calls. |
| `ouro priv <verb>` | `ouro-privileged-client` | Strictly **read-only** helper inspection over system D-Bus (`status`, `instructions`, `plan`, `transactions`, `job`). Acting verbs (`apply`, `rollback`) and `--local` are never exposed here (`CORE-009d`, ruling R17; they live exclusively in OuroManagement). Client-side `%xdg_config_home%` placeholder expansion ignores relative `XDG_CONFIG_HOME` values per the XDG Base Directory specification. |
| `ouro debug <log-filter\|timing>` | `ouro-ipc` | Session-bus `tech.moins.Ouro.Debug1` runtime inspection (`log-filter`, `timing`). |
| `ouro completions <shell>` | `clap_complete` | Emits completion scripts for `bash`, `zsh`, `fish`, or `powershell` on stdout and exits immediately (`CI-004`, E260). |

### Fast-path commands (zero runtime init)

`--help`, subcommand `--help`, `--version`, `clap` usage errors, and `ouro completions <shell>` are handled before `ouro_runtime::main_init!(AppKind::Cli)`. They create no runtime threads, touch no D-Bus or config files, and emit zero stderr on success.

## Shared exit code table

All `ouro` subcommands share the `CORE-003` exit-code table (`ouro_cli::error::ExitCode`):

| Code | Constant | Meaning |
|---|---|---|
| `0` | `ExitCode::OK` | Success (including clean `BrokenPipe` when piped to tools like `head`). |
| `1` | `ExitCode::VALIDATION` | Validation or command failure (unknown keys in `--strict`, bad theme/token, invalid look). |
| `2` | `ExitCode::USAGE` | CLI usage error (unknown flag/subcommand, malformed `key=value` param, unknown recipe/topic, missing `$EDITOR`). |
| `3` | `ExitCode::IO` | Filesystem I/O, permission, `/dev/full` write error, symlink refusal, or authorization refusal. |
| `4` | `ExitCode::CONFLICT` | Concurrent write conflict (fingerprint CAS or existing staging target). |
| `5` | `ExitCode::NEWER_VERSION` | Configuration file schema version is newer than this binary supports. |
| `6` | `ExitCode::UNTRUSTED` | Untrusted or missing `Trust::System` configuration (`NoSystemProfile` / `ConfigUntrusted`). |
| `75` | `ExitCode::TEMPFAIL` | Backing service or D-Bus endpoint not responding, busy, or timed out (`EX_TEMPFAIL`). |

## GPU-free footprint contract

`ouro-cli` is a lightweight headless binary targeting `x86_64-unknown-linux-gnu` (`#![forbid(unsafe_code)]`, Edition 2024, Rust `1.100.0`).

Release and default builds must never pull in GUI, GPU, Wayland, privileged-daemon, or test-fixture crates. The gate verifies via:

```sh
cargo tree -p ouro-cli -e normal,build,features --locked
```

that none of the following appear in the dependency graph:

- `iced*`, `wgpu*`, `naga`, `liquid-rust`
- `wayland-*`, `smithay-*`
- `ouro-privileged` (only `ouro-privileged-client` with `features = ["client"]` is linked)
- `fixture-root`
