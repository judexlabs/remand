use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

use remand_adapters::tools::{ToolProvisioner, resolve_cache_root};
use remand_adapters::{detect_stacks, required_tools_for_stacks};
use remand_core::catalog::RuleCatalog;
use remand_core::config::{Mode, OutputFormat, load_config};
use remand_core::diagnostic::Verdict;
use remand_core::diff::{DiffOptions, DiffSnapshot, collect_diff, compute_tree_hash};
use remand_core::governance::check_config_lock;
use remand_core::ratchet::evaluate_entropy_and_ratchets;
use remand_core::render::render_verdict;
use remand_guards::{GuardRunOptions, run_guards};
use serde_json::{Map, Value, json};

use super::McpRuntime;
use crate::cmd_check::CheckOptions;
use crate::cmd_fmt::FmtOptions;
use crate::runner::{CliError, base_governance_config};

pub(super) fn tool_definitions() -> Value {
    let readonly = json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true
    });
    let mutating = json!({
        "readOnlyHint": false,
        "destructiveHint": false,
        "idempotentHint": true
    });
    let mode_prop = json!({
        "type": "string",
        "enum": ["agent", "human", "ci"],
        "default": "agent",
        "description": "Evaluation mode (defaults to \"agent\")."
    });
    let changed_prop = json!({
        "type": "boolean",
        "default": false,
        "description": "Scope native adapters to changed files."
    });
    let fast_prop = json!({
        "type": "boolean",
        "default": false,
        "description": "Skip native adapters and ratchet evaluation."
    });
    let offline_prop = json!({
        "type": "boolean",
        "default": false,
        "description": "Disable automatic tool downloads and use cached tools only."
    });
    json!([
        {
            "name": "remand_check",
            "description": "Run the read-only remand verification gate (governance, guards, lint, format check, and ratchets) and return a schema-v2 JSON verdict.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "mode": mode_prop,
                    "changed": changed_prop,
                    "fast": fast_prop,
                    "offline": offline_prop
                }
            }
        },
        {
            "name": "remand_lint",
            "description": "Run governance, tree-sitter guards, lint, and ratchets without formatting checks and return a schema-v2 JSON verdict.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "mode": mode_prop,
                    "changed": changed_prop,
                    "fast": fast_prop,
                    "offline": offline_prop
                }
            }
        },
        {
            "name": "remand_diff_audit",
            "description": "Run diff collection, config-lock governance, and Tree-sitter guards only (no native adapters or ratchets).",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "mode": mode_prop
                }
            }
        },
        {
            "name": "remand_ratchet_status",
            "description": "Inspect unidirectional ratchet baselines and entropy metrics without modifying remand.toml.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "mode": mode_prop
                }
            }
        },
        {
            "name": "remand_tools_status",
            "description": "Inspect managed tool cache status and resolved cache root for detected repository stacks.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {}
            }
        },
        {
            "name": "remand_explain_rule",
            "description": "Return full built-in rule catalog metadata and remediation guidance for a rule ID.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["rule_id"],
                "properties": {
                    "rule_id": { "type": "string", "description": "Canonical rule ID (e.g., RMD-TST-004)." }
                }
            }
        },
        {
            "name": "remand_fmt",
            "description": "Format repository files using configured language formatters and return a schema-v2 JSON verdict.",
            "annotations": mutating,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "changed": changed_prop,
                    "offline": offline_prop
                }
            }
        },
        {
            "name": "remand_fix",
            "description": "Apply safe auto-fixes and formatting, then run a verification pass returning a schema-v2 JSON verdict.",
            "annotations": mutating,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "mode": mode_prop,
                    "changed": changed_prop,
                    "offline": offline_prop
                }
            }
        }
    ])
}

#[derive(Debug, Clone, Copy)]
pub(super) enum CheckTool {
    Check,
    Lint,
    Fix,
}

pub(super) fn call_check_tool(
    repo_root: &Path,
    args: &Map<String, Value>,
    tool: CheckTool,
    runtime: &McpRuntime<'_>,
) -> Result<String, String> {
    let (include_fmt, fix, allow_fast) = match tool {
        CheckTool::Check => (true, false, true),
        CheckTool::Lint => (false, false, true),
        CheckTool::Fix => (true, true, false),
    };
    if allow_fast {
        reject_unknown_keys(args, &["mode", "changed", "fast", "offline"])?;
    } else {
        reject_unknown_keys(args, &["mode", "changed", "offline"])?;
    }
    let mode = parse_mode_arg(args)?;
    let changed = parse_bool_arg(args, "changed", false)?;
    let fast = if allow_fast {
        parse_bool_arg(args, "fast", false)?
    } else {
        false
    };
    let offline = parse_bool_arg(args, "offline", false)?;

    let verdict = (runtime.run_check)(
        repo_root,
        &CheckOptions {
            mode: Some(mode),
            format: OutputFormat::Json,
            changed,
            fast,
            include_fmt,
            fix,
            offline,
            ..CheckOptions::default()
        },
    )
    .map_err(|err| err.to_string())?;
    Ok(render_verdict(&verdict, OutputFormat::Json, None))
}

pub(super) fn call_remand_diff_audit(
    repo_root: &Path,
    args: &Map<String, Value>,
) -> Result<String, String> {
    reject_unknown_keys(args, &["mode"])?;
    let mode = parse_mode_arg(args)?;
    let started = Instant::now();
    let config = load_config(repo_root).map_err(|err| err.to_string())?;
    let diff = collect_diff(
        repo_root,
        &DiffOptions {
            base: config.diff.base.clone(),
            staged_only: false,
        },
    )
    .map_err(|err| err.to_string())?;
    let tree_hash =
        compute_tree_hash(repo_root, &config.ignore.paths, false).map_err(|err| err.to_string())?;

    let mut diagnostics = Vec::new();
    let gov_config = base_governance_config(&config, mode, &diff);
    diagnostics.extend(check_config_lock(&gov_config, mode, &diff));

    let guard_out = run_guards(
        repo_root,
        &config,
        &diff,
        &GuardRunOptions {
            mode,
            suppress_ts_rules: HashSet::new(),
            fast_diff_only: true,
        },
    )
    .map_err(|err| err.to_string())?;
    diagnostics.extend(guard_out.diagnostics);

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut verdict = Verdict {
        mode,
        elapsed_ms,
        tree_hash,
        diagnostics,
        ratchet_summary: None,
    };
    verdict.sort_and_dedup();
    Ok(render_verdict(&verdict, OutputFormat::Json, None))
}

pub(super) fn call_remand_ratchet_status(
    repo_root: &Path,
    args: &Map<String, Value>,
) -> Result<String, String> {
    reject_unknown_keys(args, &["mode"])?;
    let mode = parse_mode_arg(args)?;
    let config = load_config(repo_root).map_err(|err| err.to_string())?;
    let empty_diff = DiffSnapshot {
        repo_root: repo_root.to_path_buf(),
        base_ref: None,
        has_head: false,
        files: Vec::new(),
    };
    let guard_out = run_guards(
        repo_root,
        &config,
        &empty_diff,
        &GuardRunOptions {
            mode,
            suppress_ts_rules: HashSet::new(),
            fast_diff_only: false,
        },
    )
    .map_err(|err| err.to_string())?;
    let report = evaluate_entropy_and_ratchets(repo_root, &config, &guard_out.ratchet_counts)
        .map_err(|err| err.to_string())?;

    let tracked = report
        .metrics
        .iter()
        .filter(|m| m.baseline.is_some())
        .count();
    let exceeded = report
        .diagnostics
        .iter()
        .filter(|d| d.rule_id != "RMD-RAT-002")
        .count();
    let lowerable = report
        .diagnostics
        .iter()
        .filter(|d| d.rule_id == "RMD-RAT-002")
        .count();

    let payload = json!({
        "mode": mode,
        "total_metrics": report.metrics.len(),
        "tracked_baselines": tracked,
        "exceeded": exceeded,
        "lowerable": lowerable,
        "metrics": report.metrics,
        "diagnostics": report.diagnostics,
    });
    serde_json::to_string_pretty(&payload).map_err(|err| err.to_string())
}

pub(super) fn call_remand_tools_status(
    repo_root: &Path,
    args: &Map<String, Value>,
    provisioner: &dyn ToolProvisioner,
) -> Result<String, String> {
    reject_unknown_keys(args, &[])?;
    let config = load_config(repo_root).map_err(|err| err.to_string())?;
    let stacks = detect_stacks(repo_root, &config);
    let required = required_tools_for_stacks(&stacks, &config, repo_root);
    let cache_root = resolve_cache_root(&config.tools);
    let entries = provisioner.status(&required, &config);
    let missing = entries.iter().filter(|entry| !entry.installed).count();
    let payload = json!({
        "action": "status",
        "cache_root": cache_root.display().to_string(),
        "installed": entries.len().saturating_sub(missing),
        "missing": missing,
        "tools": entries,
    });
    serde_json::to_string_pretty(&payload).map_err(|err| err.to_string())
}

pub(super) fn call_remand_explain_rule(args: &Map<String, Value>) -> Result<String, String> {
    reject_unknown_keys(args, &["rule_id"])?;
    let rule_id = args
        .get("rule_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing or empty string argument `rule_id`".to_owned())?;
    let spec = RuleCatalog::builtin()
        .get(rule_id)
        .ok_or_else(|| format!("unknown rule ID `{rule_id}`"))?;
    serde_json::to_string_pretty(spec).map_err(|err| err.to_string())
}

pub(super) fn call_remand_fmt(
    repo_root: &Path,
    args: &Map<String, Value>,
    run_fmt: &dyn Fn(&Path, &FmtOptions) -> Result<Verdict, CliError>,
) -> Result<String, String> {
    reject_unknown_keys(args, &["changed", "offline"])?;
    let changed = parse_bool_arg(args, "changed", false)?;
    let offline = parse_bool_arg(args, "offline", false)?;
    let verdict = run_fmt(
        repo_root,
        &FmtOptions {
            check: false,
            changed,
            staged: false,
            format: OutputFormat::Json,
            offline,
        },
    )
    .map_err(|err| err.to_string())?;
    Ok(render_verdict(&verdict, OutputFormat::Json, None))
}

fn reject_unknown_keys(args: &Map<String, Value>, allowed: &[&str]) -> Result<(), String> {
    for key in args.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("unexpected argument `{key}`"));
        }
    }
    Ok(())
}

fn parse_mode_arg(args: &Map<String, Value>) -> Result<Mode, String> {
    match args.get("mode") {
        None | Some(Value::Null) => Ok(Mode::Agent),
        Some(Value::String(raw)) => match raw.as_str() {
            "agent" => Ok(Mode::Agent),
            "human" => Ok(Mode::Human),
            "ci" => Ok(Mode::Ci),
            other => Err(format!(
                "invalid mode `{other}`; expected \"agent\", \"human\", or \"ci\""
            )),
        },
        Some(_) => Err("invalid argument `mode`; expected string".to_owned()),
    }
}

fn parse_bool_arg(args: &Map<String, Value>, key: &str, default: bool) -> Result<bool, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(val)) => Ok(*val),
        Some(_) => Err(format!("invalid argument `{key}`; expected boolean")),
    }
}
