//! Integration tests for the `ouro` CLI binary (`CORE-003b`, `CI-004`).

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;

fn ouro_bin() -> &'static str {
    env!("CARGO_BIN_EXE_ouro")
}

fn run_ouro(args: &[&str], xdg_root: &Path) -> std::process::Output {
    let cfg = xdg_root.join("config");
    let runtime = xdg_root.join("runtime");
    let cache = xdg_root.join("cache");
    let _ = fs::create_dir_all(&cfg);
    let _ = fs::create_dir_all(&runtime);
    let _ = fs::create_dir_all(&cache);
    Command::new(ouro_bin())
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", xdg_root)
        .env("XDG_CONFIG_HOME", &cfg)
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("XDG_CACHE_HOME", &cache)
        .output()
        .expect("spawn ouro")
}

#[test]
fn help_and_version_exit_zero_on_stdout() {
    let tmp = tempfile::tempdir().unwrap();
    for flag in ["--help", "-h", "--version", "-V"] {
        let out = run_ouro(&[flag], tmp.path());
        assert_eq!(
            out.status.code(),
            Some(0),
            "flag {flag} stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!out.stdout.is_empty(), "flag {flag} must write to stdout");
        assert!(
            out.stderr.is_empty(),
            "flag {flag} must not write to stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn unknown_command_exits_usage_2() {
    let tmp = tempfile::tempdir().unwrap();
    let out = run_ouro(&["definitely-not-a-subcommand"], tmp.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(!out.stderr.is_empty());
}

#[test]
fn completions_all_four_shells_exit_zero_without_env() {
    for shell in ["bash", "zsh", "fish", "powershell"] {
        let out = Command::new(ouro_bin())
            .args(["completions", shell])
            .env_clear()
            .output()
            .expect("spawn ouro completions");
        assert_eq!(
            out.status.code(),
            Some(0),
            "shell {shell} stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(
            !stdout.trim().is_empty(),
            "shell {shell} completion script must be non-empty"
        );
        assert!(
            stdout.contains("ouro"),
            "shell {shell} completion script must reference ouro"
        );
        assert!(
            out.stderr.is_empty(),
            "shell {shell} must not write to stderr"
        );
    }
}

#[test]
fn config_get_set_unset_explain_list_validate_schema_paths() {
    let tmp = tempfile::tempdir().unwrap();

    // Default get for built-in + registered namespaces (ipc, app, plugin)
    let out = run_ouro(&["config", "get", "config.strict"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "false");

    let out = run_ouro(&["config", "get", "ipc.method_timeout_ms"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "3000");

    let out = run_ouro(&["config", "get", "app.single_instance"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "true");

    let out = run_ouro(&["config", "list", "plugin"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("plugin."));

    // Set, get, explain, list --changed, unset
    let out = run_ouro(&["config", "set", "config.strict", "true"], tmp.path());
    assert_eq!(
        out.status.code(),
        Some(0),
        "set failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = run_ouro(&["config", "get", "config.strict"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "true");

    let out = run_ouro(&["config", "explain", "config.strict"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    let explain = String::from_utf8_lossy(&out.stdout);
    assert!(explain.contains("config.strict"));

    let out = run_ouro(&["config", "list", "--changed"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("config.strict"));

    let out = run_ouro(&["config", "unset", "config.strict"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    let out = run_ouro(&["config", "get", "config.strict"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "false");

    // Schema output is valid JSON containing registered namespaces
    let out = run_ouro(&["config", "schema"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    let schema: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("schema must be valid JSON");
    let schema_str = schema.to_string();
    for ns in ["config", "layers", "ipc", "app", "plugin"] {
        assert!(schema_str.contains(ns), "schema missing namespace {ns}");
    }

    // Paths and top-level paths alias match
    let p1 = run_ouro(&["config", "paths"], tmp.path());
    let p2 = run_ouro(&["paths"], tmp.path());
    assert_eq!(p1.status.code(), Some(0));
    assert_eq!(p2.status.code(), Some(0));
    assert_eq!(p1.stdout, p2.stdout);

    // Validate, migrate, reload
    assert_eq!(
        run_ouro(&["config", "validate"], tmp.path()).status.code(),
        Some(0)
    );
    assert_eq!(
        run_ouro(&["config", "migrate"], tmp.path()).status.code(),
        Some(0)
    );
    assert_eq!(
        run_ouro(&["config", "reload"], tmp.path()).status.code(),
        Some(0)
    );
}

#[test]
fn config_exit_codes_validation_io_newer_version_untrusted() {
    let tmp = tempfile::tempdir().unwrap();
    let user_dir = tmp.path().join("config/ouro");
    fs::create_dir_all(&user_dir).unwrap();
    let user_cfg = user_dir.join("config.toml");

    // Exit 1: strict validate rejects unknown key
    fs::write(&user_cfg, "[config]\nbogus_unknown = 1\n").unwrap();
    let out = run_ouro(&["config", "validate", "--strict"], tmp.path());
    assert_eq!(out.status.code(), Some(1));

    // Exit 5: newer-than-binary version refuses write
    fs::write(&user_cfg, "[config]\nversion = 999\n").unwrap();
    let out = run_ouro(&["config", "set", "config.strict", "true"], tmp.path());
    assert_eq!(out.status.code(), Some(5));

    // Exit 3: symlink target refused
    let real_target = tmp.path().join("elsewhere.toml");
    fs::write(&real_target, "[config]\nstrict = false\n").unwrap();
    fs::remove_file(&user_cfg).unwrap();
    symlink(&real_target, &user_cfg).unwrap();
    let out = run_ouro(&["config", "set", "config.strict", "true"], tmp.path());
    assert_eq!(out.status.code(), Some(3));

    // Repair broken config with --yes writes backup and restores valid config
    fs::remove_file(&user_cfg).unwrap();
    fs::write(&user_cfg, "[config]\nstrict = \"not-a-bool\"\n").unwrap();
    let out = run_ouro(
        &["config", "repair", "--layer", "user", "--yes"],
        tmp.path(),
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "repair stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let has_backup = fs::read_dir(&user_dir)
        .unwrap()
        .filter_map(Result::ok)
        .any(|e| e.file_name().to_string_lossy().contains(".bak-"));
    assert!(has_backup, "repair must create a .bak-<unix> backup");
}

#[test]
fn render_status_and_look_are_gpu_free() {
    let tmp = tempfile::tempdir().unwrap();

    let out = run_ouro(&["render", "status"], tmp.path());
    assert_eq!(
        out.status.code(),
        Some(0),
        "render status stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("look") || stdout.contains("Look"));
    assert!(
        stdout.contains("[GPU]"),
        "render status must include [GPU] section: {stdout}"
    );

    let out = run_ouro(&["render", "look", "solid"], tmp.path());
    assert_eq!(
        out.status.code(),
        Some(0),
        "render look solid stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("render.look = solid"));

    let out = run_ouro(&["render", "look", "not-a-valid-look"], tmp.path());
    assert_ne!(out.status.code(), Some(0));
}

#[test]
fn theme_subcommands_work_hermetically() {
    let tmp = tempfile::tempdir().unwrap();

    let out = run_ouro(&["theme", "list"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("moinstech"));

    let out = run_ouro(&["theme", "tokens"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("color.text"));

    let out = run_ouro(&["theme", "show", "color.text"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("color.text"));

    let out = run_ouro(&["theme", "check"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("status: ok"));

    let out = run_ouro(&["theme", "export-css", "--dialect", "gtk4"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("--ouro-"));

    let out = run_ouro(&["theme", "export-css", "--dialect", "gtk3"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("@define-color"));
}

#[test]
fn gpu_status_plain_and_json_work_without_vulkan_or_dbus() {
    let tmp = tempfile::tempdir().unwrap();

    let out = run_ouro(&["gpu", "status"], tmp.path());
    assert_eq!(
        out.status.code(),
        Some(0),
        "gpu status stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("switchable_hardware:"));

    let out = run_ouro(&["gpu", "status", "--json"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    let val: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("gpu status --json must be valid JSON");
    assert!(val.get("switchable_hardware").is_some());
}

#[test]
fn priv_rejects_acting_verbs_and_local_flag() {
    let tmp = tempfile::tempdir().unwrap();

    for forbidden in [
        &["priv", "apply"][..],
        &["priv", "rollback"][..],
        &["priv", "--local"][..],
        &["priv", "status", "--local", "foo"][..],
    ] {
        let out = run_ouro(forbidden, tmp.path());
        assert_eq!(
            out.status.code(),
            Some(2),
            "forbidden priv args {forbidden:?} must fail with usage exit 2"
        );
    }

    let out = run_ouro(&["priv", "--help"], tmp.path());
    assert_eq!(out.status.code(), Some(0));
    let help = String::from_utf8_lossy(&out.stdout);
    for allowed in ["status", "instructions", "plan", "transactions", "job"] {
        assert!(
            help.contains(allowed),
            "priv --help missing {allowed}: {help}"
        );
    }
    assert!(
        !help.contains("apply"),
        "priv --help must not mention apply"
    );
    assert!(
        !help.contains("rollback"),
        "priv --help must not mention rollback"
    );
    assert!(
        !help.contains("--local"),
        "priv --help must not mention --local"
    );

    // Malformed plan param exits 2 offline without needing D-Bus
    let out = run_ouro(
        &["priv", "plan", "some-recipe", "no-equals-here"],
        tmp.path(),
    );
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn debug_unreachable_bus_exits_tempfail_75() {
    let tmp = tempfile::tempdir().unwrap();
    let out = Command::new(ouro_bin())
        .args(["debug", "timing", "tech.moins.Ouro.Nonexistent"])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", tmp.path())
        .env("XDG_CONFIG_HOME", tmp.path().join("config"))
        .env("XDG_RUNTIME_DIR", tmp.path().join("runtime"))
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            "unix:path=/nonexistent/ouro-test-bus",
        )
        .output()
        .expect("spawn ouro debug");
    assert_eq!(
        out.status.code(),
        Some(75),
        "unreachable D-Bus must return EX_TEMPFAIL (75), got {:?}, stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
}
