use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use remand_core::config::{RemandConfig, Toggle};
use remand_core::diagnostic::Diagnostic;
use remand_core::progress::{NoopProgress, ProgressEvent, ProgressReporter};

use crate::detect::has_ancestor_node_modules;
use crate::ephemeral::write_ts_ephemeral_configs;
use crate::process::{
    ChangedScope, CommandRunner, CommandSpec, SystemCommandRunner, changed_scope_for_stack,
    chunk_paths_for_argv, tool_crash_diagnostic,
};
use crate::stream::run_spec_logged;
use crate::tools::{SystemToolProvisioner, ToolId, ToolProvisioner, ToolResolution};
use crate::ts_parse::parse_fmt_check_output;
pub use crate::ts_parse::parse_oxlint_json;
use crate::{
    AdapterCheckOutput, AdapterRunOptions, DetectedStack, LanguageAdapter, MAX_ARGV_BYTES,
    build_ignore_set, filter_non_ignored_targets, tool_error_diagnostics, walk_stack_files,
};

pub(crate) const TS_EXTENSIONS: &[&str] =
    &[".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"];

const TS_AND_WEB_EXTENSIONS: &[&str] = &[
    ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".css", ".scss", ".less",
    ".html", ".json", ".jsonc", ".md", ".mdx", ".yaml", ".yml",
];

pub struct TsAdapter<
    R: CommandRunner = SystemCommandRunner,
    P: ToolProvisioner = SystemToolProvisioner,
> {
    runner: R,
    tools: P,
    progress: Arc<dyn ProgressReporter>,
}

impl Default for TsAdapter<SystemCommandRunner, SystemToolProvisioner> {
    fn default() -> Self {
        Self::new()
    }
}

impl TsAdapter<SystemCommandRunner, SystemToolProvisioner> {
    pub fn new() -> Self {
        Self {
            runner: SystemCommandRunner,
            tools: SystemToolProvisioner::new(),
            progress: Arc::new(NoopProgress),
        }
    }
}

impl<R: CommandRunner, P: ToolProvisioner> TsAdapter<R, P> {
    pub fn with_runner_and_tools(runner: R, tools: P) -> Self {
        Self {
            runner,
            tools,
            progress: Arc::new(NoopProgress),
        }
    }

    pub fn with_progress(mut self, progress: Arc<dyn ProgressReporter>) -> Self {
        self.progress = progress;
        self
    }

    pub fn runner(&self) -> &R {
        &self.runner
    }

    pub fn tools(&self) -> &P {
        &self.tools
    }
}

impl<R: CommandRunner, P: ToolProvisioner> LanguageAdapter for TsAdapter<R, P> {
    fn language(&self) -> &str {
        "ts"
    }

    fn lint(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        opts: &AdapterRunOptions<'_>,
    ) -> AdapterCheckOutput {
        let targets = match changed_scope_for_stack(stack, opts.changed_files, TS_EXTENSIONS) {
            ChangedScope::Skip => return AdapterCheckOutput::default(),
            ChangedScope::Full => Vec::new(),
            ChangedScope::Files(list) => {
                let ignore_set = build_ignore_set(&config.ignore.paths);
                let filtered = filter_non_ignored_targets(list, stack, opts.repo_root, &ignore_set);
                if filtered.is_empty() {
                    return AdapterCheckOutput::default();
                }
                filtered
            }
        };

        let (type_aware, type_check) = resolve_ts_type_flags(stack, config, opts.repo_root);
        let oxc_tool = match self.tools.resolve(
            &ToolId::Oxc {
                type_aware: type_aware || type_check,
            },
            config,
            opts.offline,
        ) {
            Ok(tool) => tool,
            Err(err) => {
                return AdapterCheckOutput {
                    diagnostics: tool_error_diagnostics("ts", &stack.scope, config, &err),
                    suppressed_ts_rules_by_scope: BTreeMap::new(),
                };
            }
        };

        let generated =
            match write_ts_ephemeral_configs(opts.repo_root, &stack.scope, config, &oxc_tool) {
                Ok(cfg) => cfg,
                Err(err) => {
                    return AdapterCheckOutput {
                        diagnostics: vec![tool_crash_diagnostic(
                            "oxlint",
                            &stack.scope,
                            -1,
                            "",
                            &err.to_string(),
                            "failed to write ephemeral oxlint config",
                        )],
                        suppressed_ts_rules_by_scope: BTreeMap::new(),
                    };
                }
            };

        let chunks = if targets.is_empty() {
            vec![vec![".".to_owned()]]
        } else {
            chunk_paths_for_argv(&targets, MAX_ARGV_BYTES)
        };

        let mut diagnostics = Vec::new();
        let mut all_clean = true;
        let config_arg = generated.oxlint_config_path.to_string_lossy().into_owned();
        let ignore_patterns = oxlint_ignore_patterns_for_scope(&config.ignore.paths, &stack.scope);
        let mut env = Vec::new();
        if type_aware || type_check {
            env.push((
                "OXLINT_TSGOLINT_PATH".to_owned(),
                tsgolint_path(&oxc_tool).to_string_lossy().into_owned(),
            ));
        }
        let task_id = format!("ts:{}:lint", stack.scope);
        let detail = match (type_aware, type_check) {
            (true, true) => "oxlint --type-aware --type-check",
            (true, false) => "oxlint --type-aware",
            (false, true) => "oxlint --type-check",
            (false, false) => "oxlint",
        };
        self.progress.emit(ProgressEvent::TaskUpdate {
            id: task_id.clone(),
            detail: detail.to_owned(),
        });

        for chunk in chunks {
            let mut args = vec![
                "--config".to_owned(),
                config_arg.clone(),
                "--disable-nested-config".to_owned(),
                "--format".to_owned(),
                "json".to_owned(),
            ];
            for pattern in &ignore_patterns {
                args.push("--ignore-pattern".to_owned());
                args.push(pattern.clone());
            }
            if opts.fix {
                args.push("--fix".to_owned());
            }
            if type_aware {
                args.push("--type-aware".to_owned());
            }
            if type_check {
                args.push("--type-check".to_owned());
            }
            args.extend(chunk);

            let spec = CommandSpec {
                program: oxc_tool.bin_path.clone(),
                args,
                cwd: stack.root.clone(),
                env: env.clone(),
            };
            match run_spec_logged(
                &self.runner,
                self.progress.as_ref(),
                &task_id,
                "oxlint",
                &spec,
            ) {
                Ok(out) => match parse_oxlint_json(&out.stdout, &stack.root, &stack.scope) {
                    Ok(list) if !list.is_empty() || out.status == 0 => {
                        diagnostics.extend(list);
                    }
                    Ok(_) => {
                        all_clean = false;
                        diagnostics.push(tool_crash_diagnostic(
                            "oxlint",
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
                            "oxlint",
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
                        "oxlint",
                        &stack.scope,
                        -1,
                        "",
                        &err.to_string(),
                        "failed to launch linter",
                    ));
                }
            }
        }

        let mut suppressed_ts_rules_by_scope = BTreeMap::new();
        if all_clean && !generated.suppressed_guard_rules.is_empty() {
            suppressed_ts_rules_by_scope
                .insert(stack.scope.clone(), generated.suppressed_guard_rules);
        }

        AdapterCheckOutput {
            diagnostics,
            suppressed_ts_rules_by_scope,
        }
    }

    fn fmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
        opts: &AdapterRunOptions<'_>,
    ) -> Vec<Diagnostic> {
        if !config.languages.ts.fmt {
            return Vec::new();
        }
        let exts = if config.languages.ts.fmt_web_assets {
            TS_AND_WEB_EXTENSIONS
        } else {
            TS_EXTENSIONS
        };
        let targets = if opts.changed_files.is_some() {
            match changed_scope_for_stack(stack, opts.changed_files, exts) {
                ChangedScope::Skip => return Vec::new(),
                ChangedScope::Full => {
                    walk_stack_files(stack, opts.repo_root, config, exts, false, true).files
                }
                ChangedScope::Files(list) => {
                    let ignore_set = build_ignore_set(&config.ignore.paths);
                    filter_non_ignored_targets(list, stack, opts.repo_root, &ignore_set)
                }
            }
        } else {
            walk_stack_files(stack, opts.repo_root, config, exts, false, true).files
        };
        if targets.is_empty() {
            return Vec::new();
        }

        let oxc_tool =
            match self
                .tools
                .resolve(&ToolId::Oxc { type_aware: false }, config, opts.offline)
            {
                Ok(tool) => tool,
                Err(err) => return tool_error_diagnostics("ts", &stack.scope, config, &err),
            };
        let generated =
            match write_ts_ephemeral_configs(opts.repo_root, &stack.scope, config, &oxc_tool) {
                Ok(cfg) => cfg,
                Err(err) => {
                    return vec![tool_crash_diagnostic(
                        "oxfmt",
                        &stack.scope,
                        -1,
                        "",
                        &err.to_string(),
                        "failed to write ephemeral oxfmt config",
                    )];
                }
            };

        let oxfmt_bin = oxfmt_bin_path(&oxc_tool);
        let config_arg = generated.oxfmt_config_path.to_string_lossy().into_owned();
        let mode_flag = if check_only { "--check" } else { "--write" };
        let task_id = format!("ts:{}:fmt", stack.scope);
        let mut diagnostics = Vec::new();
        for chunk in chunk_paths_for_argv(&targets, MAX_ARGV_BYTES) {
            let mut args = vec![
                "--config".to_owned(),
                config_arg.clone(),
                "--disable-nested-config".to_owned(),
                mode_flag.to_owned(),
            ];
            args.extend(chunk);

            let spec = CommandSpec {
                program: oxfmt_bin.clone(),
                args,
                cwd: stack.root.clone(),
                env: Vec::new(),
            };
            match run_spec_logged(
                &self.runner,
                self.progress.as_ref(),
                &task_id,
                "oxfmt",
                &spec,
            ) {
                Ok(out) if out.status == 0 => {}
                Ok(out) if check_only => diagnostics.extend(parse_fmt_check_output(
                    "oxfmt",
                    &out.stdout,
                    &out.stderr,
                    out.status,
                    &stack.root,
                    &stack.scope,
                    exts,
                )),
                Ok(out) => diagnostics.push(tool_crash_diagnostic(
                    "oxfmt",
                    &stack.scope,
                    out.status,
                    &out.stdout,
                    &out.stderr,
                    "formatter command exited non-zero",
                )),
                Err(err) => diagnostics.push(tool_crash_diagnostic(
                    "oxfmt",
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
}

pub(crate) fn resolve_ts_type_flags(
    stack: &DetectedStack,
    config: &RemandConfig,
    repo_root: &Path,
) -> (bool, bool) {
    let type_aware = match config.languages.ts.type_aware {
        Toggle::Enabled => true,
        Toggle::Disabled => false,
        Toggle::Auto => {
            stack.root.join("tsconfig.json").is_file()
                && has_ancestor_node_modules(&stack.root, repo_root)
        }
    };
    let type_check = match config.languages.ts.type_check {
        Toggle::Enabled => true,
        Toggle::Disabled => false,
        Toggle::Auto => type_aware,
    };
    (type_aware, type_check)
}

fn oxfmt_bin_path(oxc_tool: &ToolResolution) -> PathBuf {
    let bin_dir = oxc_tool.root_dir.join("node_modules").join(".bin");
    if cfg!(windows) {
        let exe = bin_dir.join("oxfmt.exe");
        if exe.is_file() {
            return exe;
        }
        return bin_dir.join("oxfmt.cmd");
    }
    bin_dir.join("oxfmt")
}

fn tsgolint_path(oxc_tool: &ToolResolution) -> PathBuf {
    tsgolint_path_for(
        &oxc_tool.root_dir,
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

fn tsgolint_path_for(root_dir: &Path, os: &str, arch: &str) -> PathBuf {
    let native_pkg = match (os, arch) {
        ("macos", "aarch64") => Some(("darwin-arm64", "tsgolint")),
        ("macos", "x86_64") => Some(("darwin-x64", "tsgolint")),
        ("linux", "aarch64") => Some(("linux-arm64", "tsgolint")),
        ("linux", "x86_64") => Some(("linux-x64", "tsgolint")),
        ("windows", "aarch64") => Some(("win32-arm64", "tsgolint.exe")),
        ("windows", "x86_64") => Some(("win32-x64", "tsgolint.exe")),
        _ => None,
    };
    if let Some((pkg, bin)) = native_pkg {
        let candidate = root_dir
            .join("node_modules")
            .join("@oxlint-tsgolint")
            .join(pkg)
            .join(bin);
        if candidate.is_file() {
            return candidate;
        }
    }

    let bin_dir = root_dir.join("node_modules").join(".bin");
    let candidates: &[&str] = if os == "windows" {
        &["tsgolint.exe", "tsgolint.cmd"]
    } else {
        &["tsgolint"]
    };
    for name in candidates {
        let candidate = bin_dir.join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    bin_dir
}

fn oxlint_ignore_patterns_for_scope(ignore_paths: &[String], scope: &str) -> Vec<String> {
    let prefix = (scope != ".").then(|| format!("{scope}/"));
    let mut out = Vec::new();
    for raw in ignore_paths {
        let replaced = raw.replace('\\', "/");
        let norm = replaced.strip_prefix("./").unwrap_or(&replaced);
        if norm.is_empty() {
            continue;
        }
        match &prefix {
            None => out.push(norm.to_owned()),
            Some(pfx) => {
                if let Some(rest) = norm.strip_prefix(pfx.as_str()) {
                    if !rest.is_empty() {
                        out.push(rest.to_owned());
                    }
                } else if norm.starts_with("**/") || !norm.contains('/') {
                    out.push(norm.to_owned());
                }
            }
        }
    }
    out
}
