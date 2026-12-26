use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use ignore::WalkBuilder;
use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;
use remand_core::progress::{ProgressEvent, ProgressReporter};
use serde_json::Value;

use crate::ephemeral::{
    compute_suppressed_guard_rules, contract_comments_parity_holds, is_rule_enabled_error,
};
use crate::process::{
    CommandRunner, CommandSpec, chunk_paths_for_argv, path_to_posix, tool_crash_diagnostic,
};
use crate::stream::run_spec_logged;
use crate::ts_parse::{parse_fmt_check_output, parse_oxlint_json};
use crate::ts_source::oxlint_ignore_patterns_for_scope;
use crate::{
    AdapterCheckOutput, AdapterRunOptions, DetectedStack, MAX_ARGV_BYTES, build_ignore_set,
};

const NESTED_OXLINT_CONFIG_FILES: &[&str] = &[
    ".oxlintrc.json",
    ".oxlintrc.jsonc",
    "oxlint.config.ts",
    "oxlint.config.mts",
    "oxlint.config.cts",
    "oxlint.config.js",
    "oxlint.config.mjs",
    "oxlint.config.cjs",
];

const SKIPPED_DIRS: &[&str] = &[".git", ".remand", "node_modules", "target", "dist", "build"];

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
    if all_clean && !opts.fix && !has_nested_oxlint_config(&stack.root, opts.repo_root, config) {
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

fn has_nested_oxlint_config(stack_root: &Path, repo_root: &Path, config: &RemandConfig) -> bool {
    let ignore_set = build_ignore_set(&config.ignore.paths);
    let mut walker = WalkBuilder::new(stack_root);
    walker
        .hidden(false)
        .parents(false)
        .ignore(true)
        .git_ignore(true)
        .git_exclude(true)
        .git_global(false)
        .require_git(false);

    walker.filter_entry(|entry| {
        if entry.depth() == 0 {
            return true;
        }
        if !entry.file_type().is_some_and(|ft| ft.is_dir()) {
            return true;
        }
        let Some(name) = entry.file_name().to_str() else {
            return true;
        };
        !SKIPPED_DIRS.contains(&name)
    });

    for result in walker.build() {
        let Ok(entry) = result else {
            return true;
        };
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        if entry.path().parent() == Some(stack_root) {
            continue;
        }
        let Some(file_name) = entry.file_name().to_str() else {
            continue;
        };
        if !NESTED_OXLINT_CONFIG_FILES.contains(&file_name) {
            continue;
        }
        if let Ok(rel) = entry.path().strip_prefix(repo_root)
            && ignore_set.is_match(path_to_posix(rel))
        {
            continue;
        }
        return true;
    }

    false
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
