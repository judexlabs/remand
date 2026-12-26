use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

use remand_adapters::tools::{SystemToolProvisioner, ToolProvisioner};
use remand_adapters::{detect_stacks, required_tools_for_stacks};
use remand_core::config::{CONFIG_FILE_NAME, RemandConfig, load_config};
use remand_core::progress::ProgressReporter;

use crate::cli::{HarnessArg, PresetArg};
use crate::runner::CliError;

#[cfg(test)]
#[path = "cmd_init_tests.rs"]
mod tests;

const POST_TOOL_COMMAND: &str = "remand check --changed --fast --mode agent";
const STOP_COMMAND: &str = "remand check --mode agent";
const AGENTS_BEGIN_MARKER: &str = "<!-- remand:begin -->";
const AGENTS_END_MARKER: &str = "<!-- remand:end -->";

const AGENT_CONTRACT_BODY: &str = "\
## Remand Verification Contract

- Run `remand check --mode agent` before finishing; use `remand lint` to skip formatting or `remand fmt` to format files.
- Run `remand tools sync` when managed tools are missing in offline environments.
- When `RMD-RAT-002` appears, run `remand ratchet sync` to tighten baselines downward.
- On `ESCALATE_TO_HUMAN` (exit `2`), stop immediately and ask a human; do not edit locked configs or add `WAIVER(...)`.
- Run `remand explain <RULE_ID>` for remediation details.
";

#[cfg(test)]
pub fn run_init(
    repo_root: &Path,
    harnesses: &[HarnessArg],
    preset: PresetArg,
    sync_tools: bool,
) -> Result<String, CliError> {
    run_init_with_progress(
        repo_root,
        harnesses,
        preset,
        sync_tools,
        Arc::new(remand_core::progress::NoopProgress),
    )
}

pub fn run_init_with_progress(
    repo_root: &Path,
    harnesses: &[HarnessArg],
    preset: PresetArg,
    sync_tools: bool,
    progress: Arc<dyn ProgressReporter>,
) -> Result<String, CliError> {
    let provisioner = SystemToolProvisioner::new().with_progress(progress);
    run_init_with(repo_root, harnesses, preset, sync_tools, &provisioner)
}

pub(crate) fn run_init_with<P: ToolProvisioner>(
    repo_root: &Path,
    harnesses: &[HarnessArg],
    preset: PresetArg,
    sync_tools: bool,
    provisioner: &P,
) -> Result<String, CliError> {
    let mut actions = Vec::new();
    let config_path = repo_root.join(CONFIG_FILE_NAME);
    let initial_stacks = detect_stacks(repo_root, &RemandConfig::default());

    if config_path.exists() {
        actions.push("kept existing remand.toml".to_owned());
    } else {
        let content = render_remand_toml(preset, &initial_stacks);
        write_text(&config_path, &content)?;
        actions.push(format!("created remand.toml ({preset:?} preset)"));
    }

    if ensure_gitignore_entry(repo_root)? {
        actions.push("added .remand/ to .gitignore".to_owned());
    } else {
        actions.push(".remand/ already present in .gitignore".to_owned());
    }

    let unique: BTreeSet<HarnessArg> = harnesses.iter().copied().collect();
    for harness in unique {
        match harness {
            HarnessArg::Claude => {
                let changed = merge_claude_settings(repo_root)?;
                actions.push(if changed {
                    "updated .claude/settings.json hooks".to_owned()
                } else {
                    ".claude/settings.json hooks already configured".to_owned()
                });
            }
            HarnessArg::Cursor => {
                let path = repo_root.join(".cursor/rules/remand.mdc");
                let content = format!(
                    "---\ndescription: Remand verification contract\nalwaysApply: true\n---\n\n{AGENT_CONTRACT_BODY}"
                );
                actions.push(write_if_missing(
                    &path,
                    &content,
                    ".cursor/rules/remand.mdc",
                )?);
            }
            HarnessArg::Codex => {
                let changed = ensure_agents_contract(repo_root)?;
                actions.push(if changed {
                    "updated AGENTS.md contract".to_owned()
                } else {
                    "AGENTS.md contract already present".to_owned()
                });
            }
            HarnessArg::Antigravity => {
                let path = repo_root.join(".agents/rules/remand.md");
                actions.push(write_if_missing(
                    &path,
                    AGENT_CONTRACT_BODY,
                    ".agents/rules/remand.md",
                )?);
            }
            HarnessArg::Git => {
                actions.push(ensure_git_pre_commit(repo_root)?);
            }
        }
    }

    if sync_tools {
        let config = load_config(repo_root)?;
        let stacks = detect_stacks(repo_root, &config);
        let required = required_tools_for_stacks(&stacks, &config, repo_root);
        let synced = provisioner.sync(&required, &config)?;
        let noun = if synced.len() == 1 { "tool" } else { "tools" };
        actions.push(format!("synced {} {noun}", synced.len()));
    }

    Ok(format!("remand init complete:\n- {}", actions.join("\n- ")))
}

fn render_remand_toml(preset: PresetArg, stacks: &[remand_adapters::DetectedStack]) -> String {
    let (ts_preset, contract_comments, max_file_lines, max_files_per_dir) = match preset {
        PresetArg::Standard => ("strict", "diff", 500, 20),
        PresetArg::Strict => ("all", "all", 400, 16),
    };

    let stack_note = if stacks.is_empty() {
        "# Detected stacks: none yet".to_owned()
    } else {
        let labels: Vec<String> = stacks
            .iter()
            .map(|s| format!("{} ({})", s.language, s.scope))
            .collect();
        format!("# Detected stacks: {}", labels.join(", "))
    };

    format!(
        r#"version = 2
{stack_note}

[gate]
default_mode = "agent"
max_issues = 10
fail_on_missing_tool = true

[tools]
auto_install = true
cache_dir = ""
npm_client = "auto"

[ignore]
paths = ["tests/adversarial/**", "fixtures/**"]

[diff]
base = "HEAD"
lock_configs = [
  "remand.toml",
  "tsconfig*.json",
  "Cargo.toml",
  "pyproject.toml",
  "go.mod",
  ".github/workflows/*",
]
allow_ratchet_shrink_in_agent_mode = true

[guards]
contract_comments = "{contract_comments}"
allowed_comment_prefixes = ["WHY", "INVARIANT", "SAFETY", "WARNING", "WAIVER"]
max_file_lines = {max_file_lines}
max_files_per_dir = {max_files_per_dir}

[languages.ts]
enabled = "auto"
preset = "{ts_preset}"
type_aware = "auto"
type_check = "auto"
fmt = true
fmt_web_assets = false

[languages.ts.fmt_options]
single_quote = true
semi = true
print_width = 100
tab_width = 2
trailing_comma = "all"
sort_package_json = true

[languages.rust]
enabled = "auto"
fmt = true

[languages.python]
enabled = "auto"
fmt = true
select = ["E", "F", "B", "W", "S", "UP", "SIM", "PT", "RUF"]
ignore = []

[languages.go]
enabled = "auto"
fmt = true
allow_go_vet_fallback = false
"#
    )
}

fn ensure_gitignore_entry(repo_root: &Path) -> Result<bool, CliError> {
    let path = repo_root.join(".gitignore");
    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => String::new(),
        Err(source) => return Err(CliError::Io { path, source }),
    };

    let already_present = existing
        .lines()
        .map(str::trim)
        .any(|line| matches!(line, ".remand/" | ".remand" | "/.remand/" | "/.remand"));
    if already_present {
        return Ok(false);
    }

    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(".remand/\n");
    write_text(&path, &next)?;
    Ok(true)
}

fn merge_claude_settings(repo_root: &Path) -> Result<bool, CliError> {
    let path = repo_root.join(".claude/settings.json");
    let mut root: serde_json::Value = match std::fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).map_err(|source| CliError::Json {
            context: path.display().to_string(),
            source,
        })?,
        Err(err) if err.kind() == ErrorKind::NotFound => serde_json::json!({}),
        Err(source) => return Err(CliError::Io { path, source }),
    };

    let Some(root_obj) = root.as_object_mut() else {
        return Err(CliError::Message(
            ".claude/settings.json root must be a JSON object".to_owned(),
        ));
    };

    let hooks_val = root_obj
        .entry("hooks")
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let Some(hooks_obj) = hooks_val.as_object_mut() else {
        return Err(CliError::Message(
            ".claude/settings.json `hooks` field must be a JSON object".to_owned(),
        ));
    };

    let mut changed = false;
    changed |= ensure_claude_hook_event(
        hooks_obj,
        "PostToolUse",
        Some("Edit|Write|MultiEdit"),
        POST_TOOL_COMMAND,
    )?;
    changed |= ensure_claude_hook_event(hooks_obj, "Stop", None, STOP_COMMAND)?;

    if changed || !path.exists() {
        let mut rendered =
            serde_json::to_string_pretty(&root).map_err(|source| CliError::Json {
                context: ".claude/settings.json".to_owned(),
                source,
            })?;
        rendered.push('\n');
        write_text(&path, &rendered)?;
    }

    Ok(changed)
}

fn ensure_claude_hook_event(
    hooks_obj: &mut serde_json::Map<String, serde_json::Value>,
    event: &str,
    matcher: Option<&str>,
    command: &str,
) -> Result<bool, CliError> {
    let entries_val = hooks_obj
        .entry(event.to_owned())
        .or_insert_with(|| serde_json::Value::Array(Vec::new()));
    let Some(entries) = entries_val.as_array_mut() else {
        return Err(CliError::Message(format!(
            ".claude/settings.json `hooks.{event}` must be a JSON array"
        )));
    };

    let exists = entries.iter().any(|entry| {
        entry
            .get("hooks")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|list| {
                list.iter().any(|item| {
                    item.get("command").and_then(serde_json::Value::as_str) == Some(command)
                })
            })
    });
    if exists {
        return Ok(false);
    }

    let hook_entry = match matcher {
        Some(pattern) => serde_json::json!({
            "matcher": pattern,
            "hooks": [{ "type": "command", "command": command }]
        }),
        None => serde_json::json!({
            "hooks": [{ "type": "command", "command": command }]
        }),
    };
    entries.push(hook_entry);
    Ok(true)
}

fn ensure_agents_contract(repo_root: &Path) -> Result<bool, CliError> {
    let path = repo_root.join("AGENTS.md");
    let block = format!("{AGENTS_BEGIN_MARKER}\n{AGENT_CONTRACT_BODY}{AGENTS_END_MARKER}\n");
    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            write_text(&path, &block)?;
            return Ok(true);
        }
        Err(source) => return Err(CliError::Io { path, source }),
    };

    if existing.contains(AGENTS_BEGIN_MARKER) {
        return Ok(false);
    }

    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    if !next.is_empty() {
        next.push('\n');
    }
    next.push_str(&block);
    write_text(&path, &next)?;
    Ok(true)
}

fn ensure_git_pre_commit(repo_root: &Path) -> Result<String, CliError> {
    let path = repo_root.join(".githooks/pre-commit");
    if path.exists() {
        let existing = std::fs::read_to_string(&path).map_err(|source| CliError::Io {
            path: path.clone(),
            source,
        })?;
        return if existing.contains("remand check --staged") {
            Ok(".githooks/pre-commit already configured".to_owned())
        } else {
            Ok(
                "kept existing .githooks/pre-commit (add `remand check --staged --mode human` manually)"
                    .to_owned(),
            )
        };
    }

    let script = "#!/bin/sh\nset -eu\nexec remand check --staged --mode human\n";
    write_text(&path, script)?;
    set_executable(&path)?;
    Ok("created .githooks/pre-commit (run `git config core.hooksPath .githooks`)".to_owned())
}

fn write_if_missing(path: &Path, content: &str, label: &str) -> Result<String, CliError> {
    if path.exists() {
        Ok(format!("kept existing {label}"))
    } else {
        write_text(path, content)?;
        Ok(format!("created {label}"))
    }
}

fn write_text(path: &Path, content: &str) -> Result<(), CliError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|source| CliError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    std::fs::write(path, content).map_err(|source| CliError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), CliError> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)
        .map_err(|source| CliError::Io {
            path: path.to_path_buf(),
            source,
        })?
        .permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(path, perms).map_err(|source| CliError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<(), CliError> {
    Ok(())
}
