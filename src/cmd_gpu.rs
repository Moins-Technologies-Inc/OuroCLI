//! Dispatch for `ouro gpu status` using `ouro-gpu` Slice 1 (zero Vulkan, zero D-Bus).

use std::io::Write;
use std::path::Path;

use ouro_gpu::{
    DecisionFile, HostDetection, HostProbePaths, Rtd3State, decision_file_path,
    detect_host_sysfs_only, read_decision_file,
};
use ouro_render::status::Section;

use crate::cli::{GpuArgs, GpuCommand};
use crate::error::{ExitCode, OuroCliError, write_line_safe};

/// Execute `ouro gpu <subcommand>` against the host sysfs and `$XDG_RUNTIME_DIR/ouro/gpu-decision`.
pub fn run(args: &GpuArgs, out: &mut dyn Write) -> Result<ExitCode, OuroCliError> {
    match args.command {
        GpuCommand::Status { json } => {
            let paths = HostProbePaths::system();
            let decision_path = decision_file_path();
            run_status_with(&paths, decision_path.as_deref(), json, out)
        }
    }
}

/// Hermetic implementation of `ouro gpu status` for tests and [`run`].
///
/// ```
/// use ouro_cli::cmd_gpu::run_status_with;
/// use ouro_cli::error::ExitCode;
/// use ouro_gpu::HostProbePaths;
/// use std::path::PathBuf;
///
/// let paths = HostProbePaths {
///     pci_devices_dir: PathBuf::from("/nonexistent/pci"),
///     power_supply_dir: PathBuf::from("/nonexistent/power"),
///     nvidia_proc_gpus_dir: PathBuf::from("/nonexistent/nvidia"),
///     platform_profile_path: PathBuf::from("/nonexistent/profile"),
/// };
/// let mut out = Vec::new();
/// let code = run_status_with(&paths, None, true, &mut out).expect("status");
/// assert_eq!(code, ExitCode::OK);
/// let val: serde_json::Value = serde_json::from_slice(&out).expect("json");
/// assert_eq!(val["switchable_hardware"], false);
/// ```
pub fn run_status_with(
    paths: &HostProbePaths,
    decision_path: Option<&Path>,
    json: bool,
    out: &mut dyn Write,
) -> Result<ExitCode, OuroCliError> {
    let host = probe_host_tolerant(paths);
    let decision = read_decision_tolerant(decision_path);

    if json {
        let payload = build_status_json(&host, decision.as_ref());
        let rendered = serde_json::to_string_pretty(&payload)?;
        write_line_safe(out, &rendered)?;
    } else {
        for line in format_status_lines(&host, decision.as_ref()) {
            write_line_safe(out, &line)?;
        }
    }
    Ok(ExitCode::OK)
}

/// Build the `[GPU]` status [`Section`] attached to `ouro render status` (GPU-free, D-Bus-free).
#[must_use]
pub fn gpu_status_section(paths: &HostProbePaths, decision_path: Option<&Path>) -> Section {
    let host = probe_host_tolerant(paths);
    let decision = read_decision_tolerant(decision_path);
    let mut section = Section::new("GPU")
        .row("dual_gpu", host.is_dual_gpu().to_string())
        .row(
            "switchable_hardware",
            host.is_switchable_hardware().to_string(),
        )
        .row("rtd3", rtd3_label(&host.rtd3));

    if let Some(reason) = host.inactive_reason(true) {
        section = section.row("inactive_reason", reason);
    }
    if let Some(file) = decision {
        section = section
            .row("decision", file.decision.as_str())
            .row("generation", file.generation.to_string())
            .row("reason", file.reason.as_str());
    } else {
        section = section.row("decision", "none");
    }
    section
}

fn probe_host_tolerant(paths: &HostProbePaths) -> HostDetection {
    match detect_host_sysfs_only(paths) {
        Ok(host) => host,
        Err(_) => HostDetection {
            integrated: None,
            integrated_vendor: None,
            discrete_nvidia: None,
            has_system_battery: false,
            rtd3: Rtd3State::NotApplicable,
        },
    }
}

fn read_decision_tolerant(path: Option<&Path>) -> Option<DecisionFile> {
    path.and_then(|p| read_decision_file(p).ok().flatten())
}

fn rtd3_label(state: &Rtd3State) -> &'static str {
    match state {
        Rtd3State::Enabled => "enabled",
        Rtd3State::Disabled { .. } => "disabled",
        Rtd3State::NotApplicable => "not-applicable",
    }
}

fn format_status_lines(host: &HostDetection, decision: Option<&DecisionFile>) -> Vec<String> {
    let mut lines = vec![
        format!("dual_gpu: {}", host.is_dual_gpu()),
        format!("has_system_battery: {}", host.has_system_battery),
        format!("switchable_hardware: {}", host.is_switchable_hardware()),
        format!("rtd3: {}", rtd3_label(&host.rtd3)),
    ];
    if let Some(igpu) = &host.integrated {
        lines.push(format!(
            "integrated: {} ({:04x}:{:04x})",
            igpu.bdf, igpu.vendor, igpu.device
        ));
    }
    if let Some(dgpu) = &host.discrete_nvidia {
        lines.push(format!(
            "discrete_nvidia: {} ({:04x}:{:04x})",
            dgpu.bdf, dgpu.vendor, dgpu.device
        ));
    }
    if let Some(reason) = host.inactive_reason(true) {
        lines.push(format!("inactive_reason: {reason}"));
    }
    if let Some(file) = decision {
        lines.push(format!("decision: {}", file.decision.as_str()));
        lines.push(format!("generation: {}", file.generation));
        lines.push(format!("reason: {}", file.reason.as_str()));
        lines.push(format!("plan_raw: {}", file.plan_raw));
    } else {
        lines.push("decision: none".to_owned());
    }
    lines
}

fn build_status_json(host: &HostDetection, decision: Option<&DecisionFile>) -> serde_json::Value {
    let integrated = host.integrated.as_ref().map(|g| {
        serde_json::json!({
            "bdf": g.bdf,
            "vendor": format!("0x{:04x}", g.vendor),
            "device": format!("0x{:04x}", g.device),
            "boot_vga": g.boot_vga,
        })
    });
    let discrete_nvidia = host.discrete_nvidia.as_ref().map(|g| {
        serde_json::json!({
            "bdf": g.bdf,
            "vendor": format!("0x{:04x}", g.vendor),
            "device": format!("0x{:04x}", g.device),
            "boot_vga": g.boot_vga,
        })
    });
    let decision_json = decision.map(|d| {
        let unusable: Vec<&str> = d.unusable.iter().map(|u| u.as_str()).collect();
        serde_json::json!({
            "decision": d.decision.as_str(),
            "generation": d.generation,
            "reason": d.reason.as_str(),
            "plan_raw": d.plan_raw,
            "unusable": unusable,
        })
    });
    serde_json::json!({
        "dual_gpu": host.is_dual_gpu(),
        "has_system_battery": host.has_system_battery,
        "switchable_hardware": host.is_switchable_hardware(),
        "rtd3": rtd3_label(&host.rtd3),
        "inactive_reason": host.inactive_reason(true),
        "integrated": integrated,
        "discrete_nvidia": discrete_nvidia,
        "decision": decision_json,
    })
}
