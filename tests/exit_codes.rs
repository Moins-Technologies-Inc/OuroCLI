//! Unit and exit-code contract tests for `ouro-cli` (`CORE-003` shared exit codes 0/1/2/3/4/5/6/75).

use std::io::{self, Write};
use std::path::PathBuf;

use ouro_cli::cmd_gpu::run_status_with;
use ouro_cli::cmd_priv::parse_params;
use ouro_cli::error::{
    ExitCode, OuroCliError, ipc_error_exit_code, privileged_error_exit_code, write_all_safe,
};
use ouro_cli::run_argv;
use ouro_config::cli::CliError as CfgCliError;
use ouro_gpu::HostProbePaths;
use ouro_ipc::{IpcError, ServiceUnknownReason};
use ouro_privileged_client::{ClientError, Privileged1Error};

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
