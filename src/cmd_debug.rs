//! Dispatch for `ouro debug` (`log-filter`, `timing`) over `tech.moins.Ouro.Debug1` (`CORE-007`).

use std::io::Write;

use ouro_ipc::{Bus, BusKind, CallOpts, DEBUG1_IFACE, DEBUG1_PATH, Target};

use crate::cli::{DebugArgs, DebugCommand};
use crate::cmd_config::load_ipc_config_from_env;
use crate::error::{ExitCode, OuroCliError, write_line_safe};

/// Execute `ouro debug <subcommand>` against a running Ouro process on the session bus.
pub fn run(args: &DebugArgs, out: &mut dyn Write) -> Result<ExitCode, OuroCliError> {
    let exec = ouro_runtime::exec()?;
    let ipc_cfg = load_ipc_config_from_env();
    let bus = Bus::connect(&exec, BusKind::Session, &ipc_cfg)?;

    match &args.command {
        DebugCommand::LogFilter { target, filter } => {
            let dest = Target {
                dest: target.as_str(),
                path: DEBUG1_PATH,
                iface: DEBUG1_IFACE,
                what: "debug",
            };
            if let Some(directive) = filter {
                let _: () = bus.call(
                    &dest,
                    "SetLogFilter",
                    &(directive.as_str(),),
                    CallOpts::DEFAULT,
                )?;
                write_line_safe(out, directive)?;
            } else {
                let current: String = bus.get_prop(&dest, "LogFilter")?;
                write_line_safe(out, &current)?;
            }
            Ok(ExitCode::OK)
        }
        DebugCommand::Timing { target, json } => {
            let dest = Target {
                dest: target.as_str(),
                path: DEBUG1_PATH,
                iface: DEBUG1_IFACE,
                what: "debug",
            };
            let rows: Vec<(String, u64, u64, u64)> =
                bus.call(&dest, "Timing", &(), CallOpts::DEFAULT)?;
            if *json {
                let items: Vec<serde_json::Value> = rows
                    .iter()
                    .map(|(name, count, total_ns, max_ns)| {
                        serde_json::json!({
                            "name": name,
                            "count": count,
                            "total_ns": total_ns,
                            "max_ns": max_ns,
                        })
                    })
                    .collect();
                write_line_safe(out, &serde_json::to_string_pretty(&items)?)?;
            } else {
                for (name, count, total_ns, max_ns) in &rows {
                    write_line_safe(
                        out,
                        &format!("{name}\tcount={count}\ttotal_ns={total_ns}\tmax_ns={max_ns}"),
                    )?;
                }
            }
            Ok(ExitCode::OK)
        }
    }
}
