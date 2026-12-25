use std::io::{BufRead, Write};
use std::path::Path;

use remand_adapters::tools::{SystemToolProvisioner, ToolProvisioner};
use remand_core::diagnostic::Verdict;
use serde_json::{Map, Value, json};

use crate::cmd_check::{CheckOptions, execute_check};
use crate::cmd_fmt::{FmtOptions, execute_fmt};
use crate::runner::{CliError, EXIT_PASS};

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

pub(crate) struct McpRuntime<'a> {
    pub run_check: &'a dyn Fn(&Path, &CheckOptions) -> Result<Verdict, CliError>,
    pub run_fmt: &'a dyn Fn(&Path, &FmtOptions) -> Result<Verdict, CliError>,
    pub provisioner: &'a dyn ToolProvisioner,
}

pub fn run_mcp(repo_root: &Path) -> Result<i32, CliError> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve_mcp(repo_root, stdin.lock(), stdout.lock())?;
    Ok(EXIT_PASS)
}

pub(crate) fn serve_mcp<R: BufRead, W: Write>(
    repo_root: &Path,
    reader: R,
    writer: W,
) -> Result<(), CliError> {
    let provisioner = SystemToolProvisioner::new();
    let runtime = McpRuntime {
        run_check: &execute_check,
        run_fmt: &execute_fmt,
        provisioner: &provisioner,
    };
    serve_mcp_with(repo_root, reader, writer, &runtime)
}

pub(crate) fn serve_mcp_with<R: BufRead, W: Write>(
    repo_root: &Path,
    mut reader: R,
    mut writer: W,
    runtime: &McpRuntime<'_>,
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

        if let Some(response) = handle_line(repo_root, trimmed, runtime) {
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

fn handle_line(repo_root: &Path, raw: &str, runtime: &McpRuntime<'_>) -> Option<Value> {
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
        "tools/call" => Some(handle_tools_call(repo_root, req_id, params, runtime)),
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

fn handle_tools_call(
    repo_root: &Path,
    id: Value,
    params: Option<&Value>,
    runtime: &McpRuntime<'_>,
) -> Value {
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
        "remand_check" => tools::call_check_tool(repo_root, args, tools::CheckTool::Check, runtime),
        "remand_lint" => tools::call_check_tool(repo_root, args, tools::CheckTool::Lint, runtime),
        "remand_diff_audit" => tools::call_remand_diff_audit(repo_root, args),
        "remand_ratchet_status" => tools::call_remand_ratchet_status(repo_root, args),
        "remand_tools_status" => {
            tools::call_remand_tools_status(repo_root, args, runtime.provisioner)
        }
        "remand_explain_rule" => tools::call_remand_explain_rule(args),
        "remand_fmt" => tools::call_remand_fmt(repo_root, args, runtime.run_fmt),
        "remand_fix" => tools::call_check_tool(repo_root, args, tools::CheckTool::Fix, runtime),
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
