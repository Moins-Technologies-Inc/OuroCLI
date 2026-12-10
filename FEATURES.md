# OuroCLI feature matrix

Status values: Planned, In progress, Review, Done. Governing plans live in the OuroHub repository (`plans/ouro-core/CORE-003-ouro-config.md`, `plans/ouro-core/INTERFACES.md`).

| ID | Feature | Plan / Issue | Status |
|---|---|---|---|
| CORE-003b | `ouro` CLI host binary (`config`, `paths`, `render`, `theme`, `gpu status`, read-only `priv`, `debug`, shared exit codes `0/1/2/3/4/5/6/75`, `BrokenPipe`-safe output, GPU-free footprint) | [CORE-003-ouro-config.md](https://github.com/Moins-Technologies-Inc/OuroHub/blob/main/plans/ouro-core/CORE-003-ouro-config.md) (#1, PR #4 `ea228cc`) | Done |
| CI-004 | Standard shell completions (`ouro completions <bash\|zsh\|fish\|powershell>` + `.github/workflows/completions.yml`, E260) | [INTERFACES.md](https://github.com/Moins-Technologies-Inc/OuroHub/blob/main/plans/ouro-core/INTERFACES.md) (#2, PR #4 `ea228cc`) | Done |
| PKG-B12 (upstream) | Full `ouro paths` resolution via `ouro-locations` (currently aliases `ouro config paths`) | `ouro-locations` (repository pending) | Planned (blocked on upstream) |
| OuroGPU#6 (upstream) | `ouro gpu status --watch` and `ouro gpu run` | `Moins-Technologies-Inc/OuroGPU#6` | Planned (blocked on upstream) |
| OuroPlugin#4 (upstream) | `ouro module` subcommands via `ouro-plugin` | `Moins-Technologies-Inc/OuroPlugin#4` | Planned (blocked on upstream) |

## Shipped surface and verification (`CORE-003b`, `CI-004`)

| Area | Contract | Tests |
|---|---|---|
| CLI fast path & completions | `--help`, subcommand `--help`, `--version`, usage errors, and `ouro completions <shell>` bypass runtime init with zero stderr | `tests/cli_integration.rs` (`help_and_version_exit_zero_on_stdout`, `unknown_command_exits_usage_2`, `completions_all_four_shells_exit_zero_without_env`, `subcommand_help_bypasses_runtime_with_empty_stderr`), doctests in `src/lib.rs` |
| Configuration & paths | `ouro config` (`get`, `set`, `unset`, `explain`, `list`, `validate`, `schema`, `migrate`, `edit`, `repair`, `reload`, `paths`) and `ouro paths` alias | `tests/cli_integration.rs` (`config_get_set_unset_explain_list_validate_schema_paths`, `config_exit_codes_validation_io_newer_version_untrusted`), `tests/exit_codes.rs` (`load_ipc_config_reads_configured_timeouts_and_falls_back_on_error`) |
| Render & Theme (GPU-free) | `ouro render status`, `ouro render look <id>`, `ouro theme` (`list`, `show`, `check`, `export-css`, `tokens`) | `tests/cli_integration.rs` (`render_status_and_look_are_gpu_free`, `render_look_exit_codes_symlink_io_3_and_newer_version_5`, `theme_subcommands_work_hermetically`), `tests/exit_codes.rs` (`render_config_fs_conflict_maps_to_exit_4`) |
| GPU status (zero Vulkan/D-Bus) | `ouro gpu status [--json]` over sysfs and cached decision file | `tests/cli_integration.rs` (`gpu_status_plain_and_json_work_without_vulkan_or_dbus`), `tests/exit_codes.rs` (`gpu_status_hermetic_output_is_deterministic`) |
| Read-only `priv` & `debug` | `ouro priv` (`status`, `instructions`, `plan`, `transactions`, `job`; rejects `apply`, `rollback`, `--local`, R17); `ouro debug` (`log-filter`, `timing`) | `tests/cli_integration.rs` (`priv_rejects_acting_verbs_and_local_flag`, `debug_unreachable_bus_exits_tempfail_75`), `tests/exit_codes.rs` (`priv_param_parser_accepts_typed_values_and_rejects_malformed`, `priv_instructions_expands_placeholders_and_rejects_unknown`, `priv_xdg_config_home_rejects_relative_paths`) |
| Exit codes & stream safety | Shared exit codes `0/1/2/3/4/5/6/75`; deterministic pre-closed `BrokenPipe` exits `0` with empty stderr; `/dev/full` exits `3` | `tests/exit_codes.rs` (`shared_exit_codes_match_core_003_table`, `error_mappings_cover_all_shared_exit_codes`, `broken_pipe_does_not_panic_or_error`), `tests/cli_integration.rs` (`closed_pipe_exits_zero_with_empty_stderr`, `dev_full_help_and_version_exit_io_3`) |
| Footprint contract | `cargo tree -p ouro-cli -e normal,build,features --locked` links zero `iced*`, `wgpu*`, `naga`, `liquid-rust`, `wayland-*`, `smithay-*`, `ouro-privileged`, or `fixture-root` | Checked in release gate and PR verification |

## Deferred follow-ups

- Unifying the `ouro-config-render` pin into a single `ouro-config` `Registry` once `OuroRender` bumps `ouro-config` to `9034dc7f+`.
- Removing `[lints.clippy] all = { level = "deny", priority = -1 }` once `CORE-009d` rule (d) lands.
