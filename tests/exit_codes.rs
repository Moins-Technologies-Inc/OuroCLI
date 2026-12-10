//! Unit and exit-code contract tests for `ouro-cli` (`CORE-003` shared exit codes 0/1/2/3/4/5/6/75).

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::PathBuf;

use ouro_cli::cmd_config::load_ipc_config;
use ouro_cli::cmd_gpu::run_status_with;
use ouro_cli::cmd_priv::{parse_params, resolve_recipe_instructions, resolve_xdg_config_home};
use ouro_cli::error::{
    ExitCode, OuroCliError, ipc_error_exit_code, privileged_error_exit_code, write_all_safe,
};
use ouro_cli::run_argv;
use ouro_config::ConfigDirs;
use ouro_config::cli::CliError as CfgCliError;
use ouro_gpu::HostProbePaths;
use ouro_ipc::{IpcConfig, IpcError, ServiceUnknownReason};
use ouro_privileged_client::{ClientError, ParamValue, Privileged1Error, RecipeInfoWire};

struct BrokenPipeWriter;

impl Write for BrokenPipeWriter {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe closed"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn shared_exit_codes_match_core_003_table() {
    assert_eq!(ExitCode::OK.code(), 0);
    assert_eq!(ExitCode::VALIDATION.code(), 1);
    assert_eq!(ExitCode::USAGE.code(), 2);
    assert_eq!(ExitCode::IO.code(), 3);
    assert_eq!(ExitCode::CONFLICT.code(), 4);
    assert_eq!(ExitCode::NEWER_VERSION.code(), 5);
    assert_eq!(ExitCode::UNTRUSTED.code(), 6);
    assert_eq!(ExitCode::TEMPFAIL.code(), 75);
}

#[test]
fn error_mappings_cover_all_shared_exit_codes() {
    // 2: USAGE
    assert_eq!(
        OuroCliError::Usage("bad".to_owned()).exit_code(),
        ExitCode::USAGE
    );
    assert_eq!(
        OuroCliError::Config(CfgCliError::MissingEditor).exit_code(),
        ExitCode::USAGE
    );
    assert_eq!(
        privileged_error_exit_code(&ClientError::Helper(Privileged1Error::UnknownRecipe)),
        ExitCode::USAGE
    );

    // 3: IO
    assert_eq!(
        OuroCliError::Io(io::Error::other("disk")).exit_code(),
        ExitCode::IO
    );
    assert_eq!(
        privileged_error_exit_code(&ClientError::Helper(Privileged1Error::NotAuthorized)),
        ExitCode::IO
    );

    // 4: CONFLICT
    assert_eq!(
        OuroCliError::Config(CfgCliError::Config(ouro_config::ConfigError::Conflict {
            path: PathBuf::from("/tmp/x"),
        }))
        .exit_code(),
        ExitCode::CONFLICT
    );

    // 5: NEWER_VERSION
    assert_eq!(
        OuroCliError::Config(CfgCliError::Config(
            ouro_config::ConfigError::NewerVersion {
                namespace: "config".to_owned(),
                found: 99,
                supported: 1,
            }
        ))
        .exit_code(),
        ExitCode::NEWER_VERSION
    );

    // 6: UNTRUSTED
    assert_eq!(
        privileged_error_exit_code(&ClientError::Helper(Privileged1Error::ConfigUntrusted)),
        ExitCode::UNTRUSTED
    );

    // 75: TEMPFAIL
    assert_eq!(
        privileged_error_exit_code(&ClientError::NotRunning),
        ExitCode::TEMPFAIL
    );
    assert_eq!(
        ipc_error_exit_code(&IpcError::ServiceUnknown {
            what: "debug",
            reason: ServiceUnknownReason::NotRunning,
        }),
        ExitCode::TEMPFAIL
    );
    assert_eq!(
        ipc_error_exit_code(&IpcError::Timeout { what: "debug" }),
        ExitCode::TEMPFAIL
    );
}

#[test]
fn broken_pipe_does_not_panic_or_error() {
    let mut writer = BrokenPipeWriter;
    assert!(write_all_safe(&mut writer, b"hello world\n").is_ok());

    let mut err = Vec::new();
    let code = run_argv(["ouro", "--help"], &mut writer, &mut err).expect("help on closed pipe");
    assert_eq!(code, ExitCode::OK);
    assert!(err.is_empty());

    let code = run_argv(["ouro", "completions", "bash"], &mut writer, &mut err)
        .expect("completions on closed pipe");
    assert_eq!(code, ExitCode::OK);
    assert!(err.is_empty());
}

#[test]
fn priv_param_parser_accepts_typed_values_and_rejects_malformed() {
    let params = parse_params(&[
        "name=foo".to_owned(),
        "enabled=true".to_owned(),
        "disabled=false".to_owned(),
        "count=42".to_owned(),
        "delta=-7".to_owned(),
    ])
    .expect("valid params");
    assert_eq!(params.len(), 5);

    assert!(parse_params(&["no_equals".to_owned()]).is_err());
    assert!(parse_params(&["=empty_key".to_owned()]).is_err());
}

#[test]
fn gpu_status_hermetic_output_is_deterministic() {
    let paths = HostProbePaths {
        pci_devices_dir: PathBuf::from("/nonexistent/pci"),
        power_supply_dir: PathBuf::from("/nonexistent/power"),
        nvidia_proc_gpus_dir: PathBuf::from("/nonexistent/nvidia"),
        platform_profile_path: PathBuf::from("/nonexistent/profile"),
    };
    let mut plain = Vec::new();
    let code = run_status_with(&paths, None, false, &mut plain).expect("plain status");
    assert_eq!(code, ExitCode::OK);
    let text = String::from_utf8(plain).unwrap();
    assert_eq!(
        text,
        "dual_gpu: false\nhas_system_battery: false\nswitchable_hardware: false\nrtd3: not-applicable\ndecision: none\n"
    );
}

#[test]
fn priv_instructions_expands_placeholders_and_rejects_unknown() {
    let mut topics = BTreeMap::new();
    topics.insert(
        "setup".to_owned(),
        ParamValue::Str("Run as %user% using %xdg_config_home%/ouro/config.toml".to_owned()),
    );
    let mut info = BTreeMap::new();
    info.insert("instructions".to_owned(), ParamValue::Map(topics));
    let recipes = vec![RecipeInfoWire {
        id: "power-plan".to_owned(),
        title: "Power Plan".to_owned(),
        risk: 0,
        info,
    }];

    let text =
        resolve_recipe_instructions(&recipes, "power-plan", "setup", "operator", "/xdg/config")
            .expect("valid recipe and topic");
    assert_eq!(text, "Run as operator using /xdg/config/ouro/config.toml");

    let err =
        resolve_recipe_instructions(&recipes, "nonexistent", "setup", "operator", "/xdg/config")
            .expect_err("unknown recipe must fail");
    assert_eq!(err.exit_code(), ExitCode::USAGE);

    let err = resolve_recipe_instructions(
        &recipes,
        "power-plan",
        "missing-topic",
        "operator",
        "/xdg/config",
    )
    .expect_err("unknown topic must fail");
    assert_eq!(err.exit_code(), ExitCode::USAGE);
}

#[test]
fn load_ipc_config_reads_configured_timeouts_and_falls_back_on_error() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg_dir = tmp.path().join("config");
    let ouro_dir = cfg_dir.join("ouro");
    std::fs::create_dir_all(&ouro_dir).unwrap();
    std::fs::write(
        ouro_dir.join("config.toml"),
        "[ipc]\nmethod_timeout_ms = 4500\ninteractive_timeout_ms = 45000\n",
    )
    .unwrap();

    let dirs = ConfigDirs {
        config_dir: Some(ouro_dir),
        share_dir: tmp.path().join("share"),
        etc_dir: tmp.path().join("etc-ouro"),
        runtime_dir: Some(tmp.path().join("runtime")),
        hostname: None,
        env: Vec::new(),
        overrides: Vec::new(),
    };
    let loaded = load_ipc_config(dirs);
    assert_eq!(*loaded.method_timeout_ms(), 4500);
    assert_eq!(*loaded.interactive_timeout_ms(), 45000);

    // Broken user config falls back to IpcConfig::default()
    let bad_tmp = tempfile::tempdir().unwrap();
    let bad_cfg = bad_tmp.path().join("config");
    let bad_ouro = bad_cfg.join("ouro");
    std::fs::create_dir_all(&bad_ouro).unwrap();
    std::fs::write(bad_ouro.join("config.toml"), "[[[[not valid toml\n").unwrap();
    let bad_dirs = ConfigDirs {
        config_dir: Some(bad_ouro),
        share_dir: bad_tmp.path().join("share"),
        etc_dir: bad_tmp.path().join("etc-ouro"),
        runtime_dir: Some(bad_tmp.path().join("runtime")),
        hostname: None,
        env: Vec::new(),
        overrides: Vec::new(),
    };
    let fallback = load_ipc_config(bad_dirs);
    assert_eq!(
        *fallback.method_timeout_ms(),
        *IpcConfig::default().method_timeout_ms()
    );
}

#[test]
fn render_config_fs_conflict_maps_to_exit_4() {
    let err = OuroCliError::RenderConfig(ouro_config_render::ConfigError::Fs(
        ouro_config_render::fs::FsError::Exists {
            path: PathBuf::from("/tmp/x"),
            op: ouro_config_render::fs::FsOp::OpenTemp,
        },
    ));
    assert_eq!(err.exit_code(), ExitCode::CONFLICT);
}

#[test]
fn priv_xdg_config_home_rejects_relative_paths() {
    assert_eq!(
        resolve_xdg_config_home(Some("/custom/xdg"), Some("/h/operator")),
        "/custom/xdg"
    );
    assert_eq!(
        resolve_xdg_config_home(Some("relative/cfg"), Some("/h/operator")),
        "/h/operator/.config"
    );
    assert_eq!(
        resolve_xdg_config_home(Some("./cfg"), Some("/h/operator")),
        "/h/operator/.config"
    );
    assert_eq!(
        resolve_xdg_config_home(Some(""), Some("/h/operator")),
        "/h/operator/.config"
    );
    assert_eq!(
        resolve_xdg_config_home(None, Some("/h/operator")),
        "/h/operator/.config"
    );
    assert_eq!(
        resolve_xdg_config_home(None, Some("/h/operator/")),
        "/h/operator/.config"
    );
    assert_eq!(
        resolve_xdg_config_home(Some("relative/cfg"), Some("relative/home")),
        "~/.config"
    );
    assert_eq!(
        resolve_xdg_config_home(Some("relative/cfg"), None),
        "~/.config"
    );
    assert_eq!(resolve_xdg_config_home(None, None), "~/.config");
}
