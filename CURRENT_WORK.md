# OuroCLI: current work

State: active (core binary shipped; follow-up polish in progress).

## Recent milestones

- **PR #4 (`ea228cc`, merged on `main`)**: Implemented `ouro-cli` (`CORE-003b`, #1) and shell completions (`CI-004`, #2) with shared exit codes (`0/1/2/3/4/5/6/75`), `BrokenPipe`-safe writers, GPU-free footprint, and full workstation gate PASS.

## In progress

- **#5 (`chore/5-cli-followups`)**: PR #4 delta-review follow-ups — reject relative `XDG_CONFIG_HOME` paths in `cmd_priv` (S1), use pre-closed `std::io::pipe()` in the `BrokenPipe` integration test (S3), add `FEATURES.md` and `docs/wiki/README.md`, and update `CURRENT_WORK.md`.

## Deferred / upstream-blocked

- `ouro paths` full location roles via `ouro-locations` (`PKG-B12`).
- `ouro gpu status --watch` and `ouro gpu run` (`OuroGPU#6`).
- `ouro module` subcommands (`OuroPlugin#4`).
- `ouro-config-render` pin unification (waits for `OuroRender` to bump `ouro-config` to `9034dc7f+`).
- S2 (`[lints.clippy] all = { level = "deny", priority = -1 }` cleanup; waits for `CORE-009d` rule (d)).
