//! Read-only dispatch for `ouro priv` over `ouro-privileged-client` (`CORE-009d`, R16/R17).
//!
//! Only read-only subcommands (`status`, `instructions`, `plan`, `transactions`, `job`) are
//! exposed here; `apply`, `rollback`, and `--local` live exclusively in OuroManagement.

use std::collections::BTreeMap;
use std::io::Write;

use ouro_ipc::{Bus, BusKind, IpcConfig};
use ouro_privileged_client::{
    Client, ClientConfig, ConfirmRule, JobState, ParamValue, PlanReply, RiskTier, Start,
    TxSummaryWire,
};

use crate::cli::{PrivArgs, PrivCommand};
use crate::error::{ExitCode, OuroCliError, write_line_safe};

/// Parse `key=value` CLI parameter strings into a [`BTreeMap`] of [`ParamValue`].
///
/// ```
/// use ouro_cli::cmd_priv::parse_params;
/// use ouro_privileged_client::ParamValue;
///
/// let map = parse_params(&["unit=sshd.service".to_owned(), "dry=true".to_owned()]).expect("parse");
/// assert_eq!(map.get("unit"), Some(&ParamValue::Str("sshd.service".to_owned())));
/// assert_eq!(map.get("dry"), Some(&ParamValue::Bool(true)));
/// assert!(parse_params(&["missing-equals".to_owned()]).is_err());
/// ```
pub fn parse_params(raw: &[String]) -> Result<BTreeMap<String, ParamValue>, OuroCliError> {
    let mut map = BTreeMap::new();
    for item in raw {
        let Some((key, value)) = item.split_once('=') else {
            return Err(OuroCliError::Usage(format!(
                "invalid parameter {item:?}: expected key=value"
            )));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(OuroCliError::Usage(format!(
                "invalid parameter {item:?}: empty key"
            )));
        }
        let parsed = match value {
            "true" => ParamValue::Bool(true),
            "false" => ParamValue::Bool(false),
            other => {
                if let Ok(u) = other.parse::<u64>() {
                    ParamValue::Uint(u)
                } else if let Ok(i) = other.parse::<i64>() {
                    ParamValue::Int(i)
                } else {
                    ParamValue::Str(other.to_owned())
                }
            }
        };
        map.insert(key.to_owned(), parsed);
    }
    Ok(map)
}

/// Execute a read-only `ouro priv <subcommand>` over the system D-Bus.
pub fn run(args: &PrivArgs, out: &mut dyn Write) -> Result<ExitCode, OuroCliError> {
    // Validate parameters before opening any D-Bus connection so bad usage exits 2 offline.
    let plan_params = match &args.command {
        PrivCommand::Plan { params, .. } => Some(parse_params(params)?),
        _ => None,
    };

    let exec = ouro_runtime::exec()?;
    let bus = Bus::connect(&exec, BusKind::System, &IpcConfig::default())?;
    let client = Client::new(bus, ClientConfig::default())?;

    match &args.command {
        PrivCommand::Status { recipe, json } => {
            let report = client.status(recipe, &BTreeMap::new(), Start::UserAction)?;
            write_param_map(&report, *json, out)?;
            Ok(ExitCode::OK)
        }
        PrivCommand::Instructions { recipe, topic } => {
            let mut params = BTreeMap::new();
            params.insert("topic".to_owned(), ParamValue::Str(topic.clone()));
            let report = client.query(recipe, &params, Start::UserAction)?;
            if let Some(ParamValue::Str(text)) = report.get("instructions") {
                write_line_safe(out, text)?;
            } else {
                write_param_map(&report, false, out)?;
            }
            Ok(ExitCode::OK)
        }
        PrivCommand::Plan { recipe, json, .. } => {
            let params = plan_params.unwrap_or_default();
            let reply = client.plan(recipe, &params, Start::UserAction)?;
            write_plan(&reply, *json, out)?;
            Ok(ExitCode::OK)
        }
        PrivCommand::Transactions { json } => {
            let txs = client.transactions(Start::UserAction)?;
            write_transactions(&txs, *json, out)?;
            Ok(ExitCode::OK)
        }
        PrivCommand::Job { id, json } => {
            let status = client.job(id, Start::UserAction)?;
            if *json {
                let val = serde_json::json!({
                    "state": job_state_str(status.state),
                    "tx_id": status.tx_id,
                    "outcome": status.outcome,
                    "report": param_map_to_json(&status.report),
                });
                write_line_safe(out, &serde_json::to_string_pretty(&val)?)?;
            } else {
                write_line_safe(out, &format!("state: {}", job_state_str(status.state)))?;
                write_line_safe(out, &format!("tx_id: {}", status.tx_id))?;
                write_line_safe(out, &format!("outcome: {}", status.outcome))?;
                for (k, v) in &status.report {
                    write_line_safe(out, &format!("report.{k}: {}", format_param_value(v)))?;
                }
            }
            Ok(ExitCode::OK)
        }
    }
}

fn write_plan(reply: &PlanReply, json: bool, out: &mut dyn Write) -> Result<(), OuroCliError> {
    let tier = match reply.tier() {
        RiskTier::Low => "low",
        RiskTier::Risky => "risky",
    };
    let confirm = match reply.confirm() {
        ConfirmRule::Click => "click".to_owned(),
        ConfirmRule::Phrase { expected, .. } => format!("phrase({expected})"),
    };
    if json {
        let val = serde_json::json!({
            "recipe": reply.recipe(),
            "plan_id": reply.plan_id(),
            "digest": reply.digest(),
            "tier": tier,
            "confirm": confirm,
            "op_count": reply.op_count(),
            "action_timeout_s": reply.action_timeout_s(),
            "command": reply.command(),
            "plan": param_map_to_json(reply.raw_plan()),
        });
        write_line_safe(out, &serde_json::to_string_pretty(&val)?)?;
    } else {
        write_line_safe(out, &format!("recipe: {}", reply.recipe()))?;
        write_line_safe(out, &format!("plan_id: {}", reply.plan_id()))?;
        write_line_safe(out, &format!("digest: {}", reply.digest()))?;
        write_line_safe(out, &format!("tier: {tier}"))?;
        write_line_safe(out, &format!("confirm: {confirm}"))?;
        write_line_safe(out, &format!("op_count: {}", reply.op_count()))?;
        if let Some(cmd) = reply.command() {
            write_line_safe(out, &format!("console_command: {cmd}"))?;
        }
    }
    Ok(())
}

fn write_transactions(
    txs: &[TxSummaryWire],
    json: bool,
    out: &mut dyn Write,
) -> Result<(), OuroCliError> {
    if json {
        let items: Vec<serde_json::Value> = txs
            .iter()
            .map(|tx| {
                serde_json::json!({
                    "tx_id": tx.tx_id,
                    "recipe": tx.recipe,
                    "outcome": tx.outcome,
                    "info": param_map_to_json(&tx.info),
                })
            })
            .collect();
        write_line_safe(out, &serde_json::to_string_pretty(&items)?)?;
    } else {
        for tx in txs {
            write_line_safe(out, &format!("{}\t{}\t{}", tx.tx_id, tx.recipe, tx.outcome))?;
        }
    }
    Ok(())
}

fn write_param_map(
    map: &BTreeMap<String, ParamValue>,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), OuroCliError> {
    if json {
        let val = param_map_to_json(map);
        write_line_safe(out, &serde_json::to_string_pretty(&val)?)?;
    } else {
        for (k, v) in map {
            write_line_safe(out, &format!("{k}: {}", format_param_value(v)))?;
        }
    }
    Ok(())
}

fn param_map_to_json(map: &BTreeMap<String, ParamValue>) -> serde_json::Value {
    let mut obj = serde_json::Map::new();
    for (k, v) in map {
        obj.insert(k.clone(), param_value_to_json(v));
    }
    serde_json::Value::Object(obj)
}

fn param_value_to_json(v: &ParamValue) -> serde_json::Value {
    match v {
        ParamValue::Str(s) => serde_json::Value::String(s.clone()),
        ParamValue::Bool(b) => serde_json::Value::Bool(*b),
        ParamValue::Int(i) => serde_json::Value::Number((*i).into()),
        ParamValue::Uint(u) => serde_json::Value::Number((*u).into()),
        ParamValue::StrList(list) => serde_json::Value::Array(
            list.iter()
                .map(|s| serde_json::Value::String(s.clone()))
                .collect(),
        ),
        ParamValue::Map(m) => param_map_to_json(m),
        ParamValue::List(items) => {
            serde_json::Value::Array(items.iter().map(param_value_to_json).collect())
        }
    }
}

fn format_param_value(v: &ParamValue) -> String {
    match v {
        ParamValue::Str(s) => s.clone(),
        ParamValue::Bool(b) => b.to_string(),
        ParamValue::Int(i) => i.to_string(),
        ParamValue::Uint(u) => u.to_string(),
        ParamValue::StrList(list) => list.join(", "),
        ParamValue::Map(_) | ParamValue::List(_) => param_value_to_json(v).to_string(),
    }
}

fn job_state_str(state: JobState) -> &'static str {
    match state {
        JobState::Queued => "queued",
        JobState::Authorising => "authorising",
        JobState::Running => "running",
        JobState::Finished => "finished",
        JobState::Cancelled => "cancelled",
    }
}
