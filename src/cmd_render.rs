//! Dispatch for `ouro render status` and `ouro render look <id>` (GPU-free, `CORE-001`).

use std::io::Write;

use ouro_config_render::{ConfigDirs, OpenOptions, Registry, Store, app_name};
use ouro_gpu::{HostProbePaths, decision_file_path};
use ouro_render::cli::{Command as RenderCmd, run as render_run};
use ouro_render::config::RenderConfig;

use crate::cli::{RenderArgs, RenderCommand};
use crate::cmd_gpu::gpu_status_section;
use crate::error::{ExitCode, OuroCliError};

/// Execute `ouro render <subcommand>` without creating any GPU device or D-Bus connection.
pub fn run(args: &RenderArgs, out: &mut dyn Write) -> Result<ExitCode, OuroCliError> {
    let registry = Registry::builder().with::<RenderConfig>().build()?;
    let opts = OpenOptions::user(app_name!("ouro"), ConfigDirs::from_env());
    let (mut store, _warnings) = Store::open(&opts, &registry)?;

    match &args.command {
        RenderCommand::Status => {
            let gpu_section =
                gpu_status_section(&HostProbePaths::system(), decision_file_path().as_deref());
            let sections = [gpu_section];
            let code = render_run(
                RenderCmd::Status {
                    extra_sections: &sections,
                },
                &mut store,
                out,
            )?;
            Ok(map_render_exit(code))
        }
        RenderCommand::Look { id } => {
            let code = render_run(RenderCmd::Look { id: id.as_str() }, &mut store, out)?;
            Ok(map_render_exit(code))
        }
    }
}

fn map_render_exit(code: ouro_render::cli::ExitCode) -> ExitCode {
    if code.code() == 0 {
        ExitCode::OK
    } else {
        ExitCode::VALIDATION
    }
}
