//! Read-only dispatch for `ouro priv` over `ouro-privileged-client` (`CORE-009d`, R16/R17).
//!
//! Only read-only subcommands (`status`, `instructions`, `plan`, `transactions`, `job`) are
//! exposed here; `apply`, `rollback`, and `--local` live exclusively in OuroManagement.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use ouro_ipc::{Bus, BusKind};
use ouro_privileged_client::{
    Client, ClientConfig, ConfirmRule, JobState, ParamValue, PlanReply, RecipeInfoWire, RiskTier,
    Start, TxSummaryWire,
};

use crate::cli::{PrivArgs, PrivCommand};
use crate::cmd_config::load_ipc_config_from_env;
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

/// Resolve an instruction topic from the `Privileged1.Recipes` metadata and expand
/// `%user%` and `%xdg_config_home%` placeholders client-side (`CORE-009c`, `CORE-009d`, `CORE-009g`).
///
/// ```
/// use std::collections::BTreeMap;
/// use ouro_cli::cmd_priv::resolve_recipe_instructions;
/// use ouro_privileged_client::{ParamValue, RecipeInfoWire};
///
/// let mut topics = BTreeMap::new();
/// topics.insert("setup".to_owned(), ParamValue::Str("User %user% at %xdg_config_home%".to_owned()));
/// let mut info = BTreeMap::new();
/// info.insert("instructions".to_owned(), ParamValue::Map(topics));
/// let recipes = vec![RecipeInfoWire {
///     id: "demo".to_owned(),
///     title: "Demo".to_owned(),
///     risk: 0,
///     info,
/// }];
/// let text = resolve_recipe_instructions(&recipes, "demo", "setup", "operator", "/xdg/config")
///     .expect("resolved");
/// assert_eq!(text, "User operator at /xdg/config");
/// ```
pub fn resolve_recipe_instructions(
    recipes: &[RecipeInfoWire],
    recipe: &str,
    topic: &str,
    user: &str,
    xdg_config_home: &str,
) -> Result<String, OuroCliError> {
    let Some(found) = recipes.iter().find(|r| r.id == recipe) else {
        return Err(OuroCliError::Usage(format!("unknown recipe: {recipe}")));
    };
    let Some(ParamValue::Map(topics)) = found.info.get("instructions") else {
        return Err(OuroCliError::Usage(format!(
            "recipe {recipe:?} has no instructions"
        )));
    };
    let Some(ParamValue::Str(template)) = topics.get(topic) else {
        return Err(OuroCliError::Usage(format!(
            "unknown instruction topic {topic:?} for recipe {recipe:?}"
        )));
    };
    Ok(template
        .replace("%user%", user)
        .replace("%xdg_config_home%", xdg_config_home))
}

/// Resolve the `XDG_CONFIG_HOME` directory for `%xdg_config_home%` placeholder expansion,
/// rejecting relative paths per the XDG Base Directory specification (matching
/// `ouro_config::ConfigDirs::from_env`).
///
/// Falls back to `$HOME/.config` when `home` is non-empty and absolute, or `"~/.config"`
/// otherwise.
///
/// ```
/// use ouro_cli::cmd_priv::resolve_xdg_config_home;
///
/// assert_eq!(
///     resolve_xdg_config_home(Some("/xdg/config"), Some("/h/operator")),
///     "/xdg/config"
/// );
/// assert_eq!(
///     resolve_xdg_config_home(Some("relative/config"), Some("/h/operator")),
///     "/h/operator/.config"
/// );
/// assert_eq!(
///     resolve_xdg_config_home(Some("relative/config"), None),
///     "~/.config"
/// );
/// ```
#[must_use]
pub fn resolve_xdg_config_home(xdg_config_home: Option<&str>, home: Option<&str>) -> String {
    xdg_config_home
        .filter(|v| !v.is_empty() && Path::new(v).is_absolute())
        .map(str::to_owned)
        .or_else(|| {
            home.filter(|h| !h.is_empty() && Path::new(h).is_absolute())
                .map(|h| Path::new(h).join(".config").to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "~/.config".to_owned())
}

fn resolve_env_placeholders() -> (String, String) {
    let user = std::env::var("USER")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "root".to_owned());
    let xdg_env = std::env::var("XDG_CONFIG_HOME").ok();
    let home_env = std::env::var("HOME").ok();
    let xdg_config_home = resolve_xdg_config_home(xdg_env.as_deref(), home_env.as_deref());
    (user, xdg_config_home)
}

/// Execute a read-only `ouro priv <subcommand>` over the system D-Bus.
pub fn run(args: &PrivArgs, out: &mut dyn Write) -> Result<ExitCode, OuroCliError> {
    // Validate parameters before opening any D-Bus connection so bad usage exits 2 offline.
    let plan_params = match &args.command {
        PrivCommand::Plan { params, .. } => Some(parse_params(params)?),
        _ => None,
    };

    let exec = ouro_runtime::exec()?;
    let ipc_cfg = load_ipc_config_from_env();
    let bus = Bus::connect(&exec, BusKind::System, &ipc_cfg)?;
    let client_cfg = ClientConfig {
        interactive_timeout_ms: *ipc_cfg.interactive_timeout_ms(),
        ..ClientConfig::default()
    };
    let client = Client::new(bus, client_cfg)?;

    match &args.command {
        PrivCommand::Status { recipe, json } => {
            let report = client.status(recipe, &BTreeMap::new(), Start::UserAction)?;
            write_param_map(&report, *json, out)?;
            Ok(ExitCode::OK)
        }
        PrivCommand::Instructions { recipe, topic } => {
            let recipes = client.recipes(Start::UserAction)?;
            let (user, xdg_config_home) = resolve_env_placeholders();
            let text =
                resolve_recipe_instructions(&recipes, recipe, topic, &user, &xdg_config_home)?;
            write_line_safe(out, &text)?;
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
