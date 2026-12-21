use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::path::Path;
use std::time::Instant;

use remand_core::catalog::RuleCatalog;
use remand_core::config::{Mode, OutputFormat, load_config};
use remand_core::diagnostic::Verdict;
use remand_core::diff::{DiffOptions, DiffSnapshot, collect_diff, compute_tree_hash};
use remand_core::evidence::{EvidenceError, RECEIPT_SCHEMA_VERSION, load_receipt};
use remand_core::governance::check_config_lock;
use remand_core::ratchet::evaluate_entropy_and_ratchets;
use remand_core::render::render_verdict;
use remand_guards::{GuardRunOptions, run_guards};
use serde_json::{Map, Value, json};

use crate::cmd_check::{CheckOptions, execute_check};
use crate::runner::{CliError, EXIT_PASS, base_governance_config};

const PROTOCOL_2024_11_05: &str = "2024-11-05";
const PROTOCOL_2025_03_26: &str = "2025-03-26";

const JSONRPC_PARSE_ERROR: i64 = -32700;
const JSONRPC_INVALID_REQUEST: i64 = -32600;
const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;
const JSONRPC_INVALID_PARAMS: i64 = -32602;

#[cfg(test)]
#[path = "cmd_mcp_tests.rs"]
mod tests;
#[path = "cmd_mcp_tools.rs"]
mod tools;

pub fn run_mcp(repo_root: &Path) -> Result<i32, CliError> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve_mcp(repo_root, stdin.lock(), stdout.lock())?;
    Ok(EXIT_PASS)
}

pub(crate) fn serve_mcp<R: BufRead, W: Write>(
    repo_root: &Path,
    mut reader: R,
    mut writer: W,
) -> Result<(), CliError> {
    let mut line = String::new();
    loop {
        line.clear();
        let bytes = reader.read_line(&mut line).map_err(|source| CliError::Io {
            path: "<stdin>".into(),
            source,
        })?;
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(response) = handle_line(repo_root, trimmed) {
            write_json_line(&mut writer, &response)?;
        }
    }
    Ok(())
}

fn write_json_line<W: Write>(writer: &mut W, value: &Value) -> Result<(), CliError> {
    let encoded = serde_json::to_string(value).map_err(|source| CliError::Json {
        context: "MCP response".to_owned(),
        source,
    })?;
    writer
        .write_all(encoded.as_bytes())
        .and_then(|()| writer.write_all(b"\n"))
        .and_then(|()| writer.flush())
        .map_err(|source| CliError::Io {
            path: "<stdout>".into(),
            source,
        })
}

fn handle_line(repo_root: &Path, raw: &str) -> Option<Value> {
    let parsed: Value = match serde_json::from_str(raw) {
        Ok(val) => val,
        Err(err) => {
            return Some(rpc_error(
                Value::Null,
                JSONRPC_PARSE_ERROR,
                format!("parse error: {err}"),
            ));
        }
    };

    let Some(obj) = parsed.as_object() else {
        return Some(rpc_error(
            Value::Null,
            JSONRPC_INVALID_REQUEST,
            "invalid request: expected JSON object",
        ));
    };

    let id = obj.get("id").cloned();
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(rpc_error(
            id.unwrap_or(Value::Null),
            JSONRPC_INVALID_REQUEST,
            "invalid request: jsonrpc must be \"2.0\"",
        ));
    }

    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return Some(rpc_error(
            id.unwrap_or(Value::Null),
            JSONRPC_INVALID_REQUEST,
            "invalid request: method must be a string",
        ));
    };

    // WHY: Per JSON-RPC 2.0, notifications omit `id` and must never receive a response frame.
    let req_id = id?;

    let params = obj.get("params");
    match method {
        "initialize" => Some(handle_initialize(req_id, params)),
        "tools/list" => Some(rpc_ok(
            req_id,
            json!({ "tools": tools::tool_definitions() }),
        )),
        "tools/call" => Some(handle_tools_call(repo_root, req_id, params)),
        _ => Some(rpc_error(
            req_id,
            JSONRPC_METHOD_NOT_FOUND,
            format!("method not found: {method}"),
        )),
    }
}

fn handle_initialize(id: Value, params: Option<&Value>) -> Value {
    let requested = params
        .and_then(Value::as_object)
        .and_then(|map| map.get("protocolVersion"))
        .and_then(Value::as_str);
    let negotiated = match requested {
        Some(PROTOCOL_2024_11_05) => PROTOCOL_2024_11_05,
        _ => PROTOCOL_2025_03_26,
    };

    rpc_ok(
        id,
        json!({
            "protocolVersion": negotiated,
            "capabilities": {
                "tools": {}
            },
            "serverInfo": {
                "name": "remand",
                "version": env!("CARGO_PKG_VERSION")
            }
        }),
    )
}

fn handle_tools_call(repo_root: &Path, id: Value, params: Option<&Value>) -> Value {
    let Some(param_obj) = params.and_then(Value::as_object) else {
        return rpc_error(
            id,
            JSONRPC_INVALID_PARAMS,
            "invalid params: expected object",
        );
    };
    let Some(name) = param_obj.get("name").and_then(Value::as_str) else {
        return rpc_error(
            id,
            JSONRPC_INVALID_PARAMS,
            "invalid params: name must be a string",
        );
    };
    let empty_args = Map::new();
    let args = match param_obj.get("arguments") {
        None | Some(Value::Null) => &empty_args,
        Some(Value::Object(map)) => map,
        Some(_) => {
            return rpc_error(
                id,
                JSONRPC_INVALID_PARAMS,
                "invalid params: arguments must be an object",
            );
        }
    };

    let outcome = match name {
        "remand_check" => call_remand_check(repo_root, args),
        "remand_diff_audit" => call_remand_diff_audit(repo_root, args),
        "remand_ratchet_status" => call_remand_ratchet_status(repo_root, args),
        "remand_test_receipt" => call_remand_test_receipt(repo_root, args),
        "remand_explain_rule" => call_remand_explain_rule(args),
        _ => Err(format!("unknown tool `{name}`")),
    };

    match outcome {
        Ok(text) => rpc_ok(id, tool_result(text, false)),
        Err(message) => {
            let err_json = json!({ "error": message }).to_string();
            rpc_ok(id, tool_result(err_json, true))
        }
    }
}

fn call_remand_check(repo_root: &Path, args: &Map<String, Value>) -> Result<String, String> {
    reject_unknown_keys(args, &["mode", "changed", "fast", "require_evidence"])?;
    let mode = parse_mode_arg(args)?;
    let changed = parse_bool_arg(args, "changed", false)?;
    let fast = parse_bool_arg(args, "fast", false)?;
    let require_evidence = parse_bool_arg(args, "require_evidence", false)?;

    let verdict = execute_check(
        repo_root,
        &CheckOptions {
            mode: Some(mode),
            format: OutputFormat::Json,
            changed,
            fast,
            require_evidence,
            ..CheckOptions::default()
        },
    )
    .map_err(|err| err.to_string())?;
    Ok(render_verdict(&verdict, OutputFormat::Json, None))
}

fn call_remand_diff_audit(repo_root: &Path, args: &Map<String, Value>) -> Result<String, String> {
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
        evidence_summary: None,
    };
    verdict.sort_and_dedup();
    Ok(render_verdict(&verdict, OutputFormat::Json, None))
}

fn call_remand_ratchet_status(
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

fn call_remand_test_receipt(repo_root: &Path, args: &Map<String, Value>) -> Result<String, String> {
    reject_unknown_keys(args, &[])?;
    let config = load_config(repo_root).map_err(|err| err.to_string())?;
    let current_tree_hash =
        compute_tree_hash(repo_root, &config.ignore.paths, true).map_err(|err| err.to_string())?;

    let (exists, fresh, receipt_val, error_msg) = match load_receipt(repo_root, &config) {
        Ok(None) => (false, None, Value::Null, Value::Null),
        Ok(Some(receipt)) => {
            let is_fresh = receipt.schema_version == RECEIPT_SCHEMA_VERSION
                && receipt.tree_hash == current_tree_hash;
            let serialized = serde_json::to_value(receipt).map_err(|err| err.to_string())?;
            (true, Some(is_fresh), serialized, Value::Null)
        }
        Err(EvidenceError::Parse { source, .. }) => (
            true,
            Some(false),
            Value::Null,
            Value::String(format!("corrupt or unparseable test receipt: {source}")),
        ),
        Err(err) => return Err(err.to_string()),
    };

    let payload = json!({
        "receipt_path": config.evidence.receipt_path,
        "require_receipt": config.evidence.require_receipt,
        "exists": exists,
        "current_tree_hash": current_tree_hash,
        "fresh": fresh,
        "receipt": receipt_val,
        "error": error_msg,
    });
    serde_json::to_string_pretty(&payload).map_err(|err| err.to_string())
}

fn call_remand_explain_rule(args: &Map<String, Value>) -> Result<String, String> {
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

fn tool_result(text: String, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error
    })
}

fn rpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn rpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into()
        }
    })
}
