use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;
use remand_core::progress::{ProgressEvent, ProgressReporter};
use serde_json::Value;

use crate::ephemeral::{
    compute_suppressed_guard_rules, contract_comments_parity_holds, is_rule_enabled_error,
};
use crate::process::{CommandRunner, CommandSpec, chunk_paths_for_argv, tool_crash_diagnostic};
use crate::stream::run_spec_logged;
use crate::ts_parse::{parse_fmt_check_output, parse_oxlint_json};
use crate::ts_source::oxlint_ignore_patterns_for_scope;
use crate::{AdapterCheckOutput, AdapterRunOptions, DetectedStack, MAX_ARGV_BYTES};

pub(crate) struct NativeCommand<'a> {
    pub program: &'a Path,
    pub prefix_args: &'a [String],
    pub label: &'a str,
}

pub(crate) fn run_native_lint<R: CommandRunner>(
    stack: &DetectedStack,
    config: &RemandConfig,
    opts: &AdapterRunOptions<'_>,
    targets: &[String],
    cmd: NativeCommand<'_>,
    runner: &R,
    progress: &dyn ProgressReporter,
) -> AdapterCheckOutput {
    let chunks = if targets.is_empty() {
        vec![vec![".".to_owned()]]
    } else {
        chunk_paths_for_argv(targets, MAX_ARGV_BYTES)
    };
    let ignore_patterns = oxlint_ignore_patterns_for_scope(&config.ignore.paths, &stack.scope);
    let task_id = format!("ts:{}:lint", stack.scope);
    progress.emit(ProgressEvent::TaskUpdate {
        id: task_id.clone(),
        detail: format!("{} (native)", cmd.label),
    });

    let mut diagnostics = Vec::new();
    let mut all_clean = true;

    for chunk in chunks {
        let mut args = cmd.prefix_args.to_vec();
        args.extend([
            "--format".to_owned(),
            "json".to_owned(),
            "--no-error-on-unmatched-pattern".to_owned(),
        ]);
        for pattern in &ignore_patterns {
            args.push("--ignore-pattern".to_owned());
            args.push(pattern.clone());
        }
        if opts.fix {
            args.push("--fix".to_owned());
        }
        args.extend(chunk);

        let spec = CommandSpec {
            program: cmd.program.to_path_buf(),
            args,
            cwd: stack.root.clone(),
            env: Vec::new(),
        };
        match run_spec_logged(runner, progress, &task_id, cmd.label, &spec) {
            Ok(out) => match parse_oxlint_json(&out.stdout, &stack.root, &stack.scope) {
                Ok(list) if !list.is_empty() || out.status == 0 => {
                    diagnostics.extend(list);
                }
                Ok(_) => {
                    all_clean = false;
                    diagnostics.push(tool_crash_diagnostic(
                        cmd.label,
                        &stack.scope,
                        out.status,
                        &out.stdout,
                        &out.stderr,
                        "linter exited non-zero without emitting diagnostics",
                    ));
                }
                Err(reason) => {
                    all_clean = false;
                    diagnostics.push(tool_crash_diagnostic(
                        cmd.label,
                        &stack.scope,
                        out.status,
                        &out.stdout,
                        &out.stderr,
                        &reason,
                    ));
                }
            },
            Err(err) => {
                all_clean = false;
                diagnostics.push(tool_crash_diagnostic(
                    cmd.label,
                    &stack.scope,
                    -1,
                    "",
                    &err.to_string(),
                    "failed to launch linter",
                ));
            }
        }
    }

    let mut suppressed_guard_rules_by_stack = BTreeMap::new();
    if all_clean {
        let mut print_args = cmd.prefix_args.to_vec();
        print_args.push("--print-config".to_owned());
        let print_spec = CommandSpec {
            program: cmd.program.to_path_buf(),
            args: print_args,
            cwd: stack.root.clone(),
            env: Vec::new(),
        };
        if let Ok(out) = run_spec_logged(runner, progress, &task_id, cmd.label, &print_spec)
            && out.status == 0
        {
            let suppressed = suppressed_from_print_config(&out.stdout, config);
            if !suppressed.is_empty() {
                suppressed_guard_rules_by_stack
                    .insert(("ts".to_owned(), stack.scope.clone()), suppressed);
            }
        }
    }

    AdapterCheckOutput {
        diagnostics,
        suppressed_guard_rules_by_stack,
    }
}

pub(crate) fn run_native_fmt<R: CommandRunner>(
    stack: &DetectedStack,
    check_only: bool,
    targets: &[String],
    exts: &[&str],
    cmd: NativeCommand<'_>,
    runner: &R,
    progress: &dyn ProgressReporter,
) -> Vec<Diagnostic> {
    let mode_flag = if check_only { "--check" } else { "--write" };
    let task_id = format!("ts:{}:fmt", stack.scope);
    progress.emit(ProgressEvent::TaskUpdate {
        id: task_id.clone(),
        detail: format!("{} (native)", cmd.label),
    });

    let mut diagnostics = Vec::new();
    for chunk in chunk_paths_for_argv(targets, MAX_ARGV_BYTES) {
        let mut args = cmd.prefix_args.to_vec();
        args.push(mode_flag.to_owned());
        args.push("--no-error-on-unmatched-pattern".to_owned());
        args.extend(chunk);

        let spec = CommandSpec {
            program: cmd.program.to_path_buf(),
            args,
            cwd: stack.root.clone(),
            env: Vec::new(),
        };
        match run_spec_logged(runner, progress, &task_id, cmd.label, &spec) {
            Ok(out) if out.status == 0 => {}
            Ok(out) if check_only => diagnostics.extend(parse_fmt_check_output(
                cmd.label,
                &out.stdout,
                &out.stderr,
                out.status,
                &stack.root,
                &stack.scope,
                exts,
            )),
            Ok(out) => diagnostics.push(tool_crash_diagnostic(
                cmd.label,
                &stack.scope,
                out.status,
                &out.stdout,
                &out.stderr,
                "formatter command exited non-zero",
            )),
            Err(err) => diagnostics.push(tool_crash_diagnostic(
                cmd.label,
                &stack.scope,
                -1,
                "",
                &err.to_string(),
                "failed to launch formatter",
            )),
        }
    }
    diagnostics
}

pub(crate) fn suppressed_from_print_config(stdout: &str, config: &RemandConfig) -> HashSet<String> {
    let Ok(doc) = serde_json::from_str::<Value>(stdout) else {
        return HashSet::new();
    };
    let Some(rules_obj) = doc.get("rules").and_then(Value::as_object) else {
        return HashSet::new();
    };
    let mut effective: BTreeMap<String, Value> = rules_obj
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    if let Some(overrides) = doc.get("overrides").and_then(Value::as_array) {
        for entry in overrides {
            let Some(ov_rules) = entry.get("rules").and_then(Value::as_object) else {
                continue;
            };
            for (name, val) in ov_rules {
                if !is_rule_enabled_error(val) {
                    effective.remove(name);
                }
            }
        }
    }

    let mut suppressed = compute_suppressed_guard_rules(&effective);
    if !contract_comments_parity_holds(config) {
        suppressed.remove("RMD-CMT-001");
    }
    suppressed
}

#[cfg(test)]
mod tests {
    use remand_core::config::CommentScope;

    use super::*;

    #[test]
    fn suppressed_from_print_config_handles_deny_overrides_and_comment_scope() {
        let sample = r#"{
            "rules": {
                "remand-lint/no-fixed-sleep": "deny",
                "remand-lint/no-flake-masking": ["deny", { "max": 0 }],
                "remand-lint/no-conditional-expect": "warn",
                "remand-lint/no-silent-catch": "error",
                "remand-lint/no-double-type-assertion": "deny",
                "remand-lint/no-unsafe-type-escape": "deny",
                "remand-lint/contract-comments": "deny"
            },
            "overrides": [
                {
                    "files": ["**/*.test.ts"],
                    "rules": {
                        "remand-lint/no-double-type-assertion": "allow"
                    }
                }
            ]
        }"#;

        let mut cfg_diff = RemandConfig::default();
        cfg_diff.guards.contract_comments = CommentScope::Diff;
        let diff_sup = suppressed_from_print_config(sample, &cfg_diff);
        assert!(diff_sup.contains("RMD-TST-004"));
        assert!(diff_sup.contains("RMD-TST-005"));
        assert!(diff_sup.contains("RMD-INT-001"));
        assert!(!diff_sup.contains("RMD-INT-003"));
        assert!(!diff_sup.contains("RMD-INT-002"));
        assert!(!diff_sup.contains("RMD-CMT-001"));

        let mut cfg_all = RemandConfig::default();
        cfg_all.guards.contract_comments = CommentScope::All;
        let all_sup = suppressed_from_print_config(sample, &cfg_all);
        assert!(all_sup.contains("RMD-CMT-001"));

        assert!(suppressed_from_print_config("not json", &cfg_all).is_empty());
        assert!(suppressed_from_print_config("{}", &cfg_all).is_empty());
    }
}
