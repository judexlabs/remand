use std::path::{Path, PathBuf};

use remand_core::catalog::Domain;
use remand_core::config::{
    CustomFmtCheckFormat, CustomLanguageConfig, CustomLintConfig, CustomLintFormat, RemandConfig,
};
use remand_core::diagnostic::Diagnostic;

pub use crate::custom_parse::{
    CustomDiagDefaults, parse_generic_json_diagnostics, parse_regex_diagnostics,
    parse_sarif_diagnostics,
};
use crate::process::{
    AdapterDiagnosticInput, ChangedScope, CommandOutput, CommandRunner, CommandSpec,
    SystemCommandRunner, adapter_diagnostic, changed_scope_for_stack, chunk_paths_for_argv,
    format_diagnostic, normalize_diag_path, path_to_posix, tool_crash_diagnostic, truncate_snippet,
};
use crate::tools::{SystemToolProvisioner, ToolId, ToolProvisioner};
use crate::{
    AdapterCheckOutput, AdapterRunOptions, DetectedStack, LanguageAdapter, MAX_ARGV_BYTES,
    build_ignore_set, filter_non_ignored_targets, tool_error_diagnostics, walk_stack_files,
};

const MAX_SNIPPET_CHARS: usize = 240;

pub struct CustomLanguageAdapter<
    R: CommandRunner = SystemCommandRunner,
    P: ToolProvisioner = SystemToolProvisioner,
> {
    language_id: String,
    runner: R,
    tools: P,
}

impl CustomLanguageAdapter<SystemCommandRunner, SystemToolProvisioner> {
    pub fn new(language_id: impl Into<String>) -> Self {
        Self::with_runner_and_tools(
            language_id,
            SystemCommandRunner,
            SystemToolProvisioner::new(),
        )
    }
}

impl<R: CommandRunner, P: ToolProvisioner> CustomLanguageAdapter<R, P> {
    pub fn with_runner_and_tools(language_id: impl Into<String>, runner: R, tools: P) -> Self {
        Self {
            language_id: language_id.into(),
            runner,
            tools,
        }
    }

    pub fn runner(&self) -> &R {
        &self.runner
    }

    pub fn tools(&self) -> &P {
        &self.tools
    }

    fn resolve_bin_path(
        &self,
        lang_cfg: &CustomLanguageConfig,
        stack: &DetectedStack,
        config: &RemandConfig,
        opts: &AdapterRunOptions<'_>,
    ) -> Result<Option<PathBuf>, Vec<Diagnostic>> {
        if lang_cfg.tool.is_none() {
            return Ok(None);
        }
        self.tools
            .resolve(
                &ToolId::Custom(self.language_id.clone()),
                config,
                opts.offline,
            )
            .map(|res| Some(res.bin_path))
            .map_err(|err| tool_error_diagnostics(&self.language_id, &stack.scope, config, &err))
    }

    fn run_template_batches<F>(
        &self,
        template: &[String],
        bin_path: Option<&Path>,
        stack: &DetectedStack,
        repo_root: &Path,
        targets: &[String],
        mut handle_output: F,
    ) -> Vec<Diagnostic>
    where
        F: FnMut(&CommandOutput, &mut Vec<Diagnostic>),
    {
        let has_files_token = template.iter().any(|tok| tok == "{files}");
        let chunks = if has_files_token {
            chunk_paths_for_argv(targets, MAX_ARGV_BYTES)
        } else {
            vec![Vec::new()]
        };

        let mut diagnostics = Vec::new();
        for chunk in &chunks {
            match build_command_spec(
                template,
                bin_path,
                stack,
                repo_root,
                chunk,
                &self.language_id,
            ) {
                Ok(spec) => match self.runner.run(&spec) {
                    Ok(out) => handle_output(&out, &mut diagnostics),
                    Err(err) => diagnostics.push(tool_crash_diagnostic(
                        &self.language_id,
                        &stack.scope,
                        -1,
                        "",
                        &err.to_string(),
                        &format!("failed to launch `{}`", spec.program.display()),
                    )),
                },
                Err(diag) => {
                    diagnostics.push(*diag);
                    break;
                }
            }
        }
        diagnostics
    }
}

impl<R: CommandRunner, P: ToolProvisioner> LanguageAdapter for CustomLanguageAdapter<R, P> {
    fn language(&self) -> &str {
        &self.language_id
    }

    fn lint(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        opts: &AdapterRunOptions<'_>,
    ) -> AdapterCheckOutput {
        let Some((lang_cfg, lint)) = config
            .languages
            .custom
            .get(&self.language_id)
            .and_then(|cfg| cfg.lint.as_ref().map(|l| (cfg, l)))
        else {
            return AdapterCheckOutput::default();
        };
        let Some(targets) = resolve_targets(lang_cfg, stack, opts, config) else {
            return AdapterCheckOutput::default();
        };
        let bin_path = match self.resolve_bin_path(lang_cfg, stack, config, opts) {
            Ok(path) => path,
            Err(diagnostics) => {
                return AdapterCheckOutput {
                    diagnostics,
                    ..AdapterCheckOutput::default()
                };
            }
        };
        let template = if opts.fix {
            lint.fix_command.as_deref().unwrap_or(&lint.command)
        } else {
            &lint.command
        };
        let defaults = CustomDiagDefaults::from_lint_config(&self.language_id, lint);
        let diagnostics = self.run_template_batches(
            template,
            bin_path.as_deref(),
            stack,
            opts.repo_root,
            &targets,
            |out, diags| {
                handle_lint_output(&self.language_id, lint, &defaults, out, stack, diags);
            },
        );
        AdapterCheckOutput {
            diagnostics,
            ..AdapterCheckOutput::default()
        }
    }

    fn fmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
        opts: &AdapterRunOptions<'_>,
    ) -> Vec<Diagnostic> {
        let Some((lang_cfg, fmt)) = config
            .languages
            .custom
            .get(&self.language_id)
            .and_then(|cfg| cfg.fmt.as_ref().map(|f| (cfg, f)))
        else {
            return Vec::new();
        };
        let template = if check_only {
            let Some(check_cmd) = fmt.check_command.as_deref() else {
                return Vec::new();
            };
            check_cmd
        } else {
            &fmt.command
        };
        let Some(targets) = resolve_targets(lang_cfg, stack, opts, config) else {
            return Vec::new();
        };
        let bin_path = match self.resolve_bin_path(lang_cfg, stack, config, opts) {
            Ok(path) => path,
            Err(diagnostics) => return diagnostics,
        };
        let fix_cmd_display = format_fix_command_display(&fmt.command, lang_cfg, &self.language_id);
        let ctx = FmtCtx {
            lang_id: &self.language_id,
            check_only,
            check_format: fmt.check_format,
            fix_cmd_display: &fix_cmd_display,
            stack,
        };
        self.run_template_batches(
            template,
            bin_path.as_deref(),
            stack,
            opts.repo_root,
            &targets,
            |out, diags| handle_fmt_output(&ctx, out, diags),
        )
    }
}

fn handle_lint_output(
    lang_id: &str,
    lint: &CustomLintConfig,
    defaults: &CustomDiagDefaults,
    out: &CommandOutput,
    stack: &DetectedStack,
    diags: &mut Vec<Diagnostic>,
) {
    let scope = stack.scope.as_str();
    let crash = |reason: &str| {
        tool_crash_diagnostic(lang_id, scope, out.status, &out.stdout, &out.stderr, reason)
    };
    let parsed = match lint.format {
        CustomLintFormat::Sarif => {
            parse_sarif_diagnostics(&out.stdout, &stack.root, scope, lang_id, defaults)
        }
        CustomLintFormat::Json => {
            parse_generic_json_diagnostics(&out.stdout, &stack.root, scope, lang_id, defaults)
        }
        CustomLintFormat::Regex => match lint.regex.as_deref() {
            Some(pattern) => {
                let combined = format!("{}\n{}", out.stdout, out.stderr);
                parse_regex_diagnostics(&combined, pattern, &stack.root, scope, lang_id, defaults)
            }
            None => Err(format!("missing `lint.regex` for `{lang_id}`")),
        },
        CustomLintFormat::ExitCode => {
            if out.status != 0 {
                let detail = summarize_output(&out.stdout, &out.stderr);
                diags.push(adapter_diagnostic(AdapterDiagnosticInput {
                    rule_id: format!("{lang_id}/exit-code"),
                    domain: Domain::Correctness,
                    file: scope.to_owned(),
                    line: 1,
                    col: 1,
                    summary: format!(
                        "`{lang_id}` lint exited with status {}: {detail}",
                        out.status
                    ),
                    why: defaults.why.clone(),
                    fix: defaults.fix.clone(),
                    do_not: defaults.do_not.clone(),
                    engine: lang_id.to_owned(),
                }));
            }
            return;
        }
    };
    match parsed {
        Ok(list) if !list.is_empty() || out.status == 0 => diags.extend(list),
        Ok(_) => diags.push(crash("exited non-zero without emitting diagnostics")),
        Err(reason) => diags.push(crash(&reason)),
    }
}

struct FmtCtx<'a> {
    lang_id: &'a str,
    check_only: bool,
    check_format: CustomFmtCheckFormat,
    fix_cmd_display: &'a str,
    stack: &'a DetectedStack,
}

fn handle_fmt_output(ctx: &FmtCtx<'_>, out: &CommandOutput, diags: &mut Vec<Diagnostic>) {
    let scope = ctx.stack.scope.as_str();
    let crash = |reason: &str| {
        tool_crash_diagnostic(
            ctx.lang_id,
            scope,
            out.status,
            &out.stdout,
            &out.stderr,
            reason,
        )
    };
    if !ctx.check_only {
        if out.status != 0 {
            diags.push(crash("formatter exited non-zero"));
        }
        return;
    }
    match ctx.check_format {
        CustomFmtCheckFormat::ListFiles => {
            let before = diags.len();
            for line in out.stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
                let norm = normalize_diag_path(line, &ctx.stack.root, scope);
                diags.push(format_diagnostic(
                    ctx.lang_id,
                    &norm,
                    1,
                    ctx.fix_cmd_display,
                ));
            }
            if diags.len() == before && out.status != 0 {
                diags.push(crash(
                    "formatter check exited non-zero without listing files",
                ));
            }
        }
        CustomFmtCheckFormat::ExitCode if out.status != 0 => {
            diags.push(format_diagnostic(
                ctx.lang_id,
                scope,
                1,
                ctx.fix_cmd_display,
            ));
        }
        CustomFmtCheckFormat::ExitCode => {}
    }
}

fn resolve_targets(
    lang_cfg: &CustomLanguageConfig,
    stack: &DetectedStack,
    opts: &AdapterRunOptions<'_>,
    config: &RemandConfig,
) -> Option<Vec<String>> {
    let exts: Vec<String> = lang_cfg
        .extensions
        .iter()
        .filter(|e| !e.is_empty())
        .map(|e| {
            if e.starts_with('.') {
                e.clone()
            } else {
                format!(".{e}")
            }
        })
        .collect();
    let ext_refs: Vec<&str> = exts.iter().map(String::as_str).collect();
    if ext_refs.is_empty() && !lang_cfg.manifests.is_empty() {
        return match opts.changed_files {
            None => Some(vec![".".to_owned()]),
            Some(files) => has_changed_manifest_in_scope(stack, files, &lang_cfg.manifests)
                .then(|| vec![".".to_owned()]),
        };
    }
    match changed_scope_for_stack(stack, opts.changed_files, &ext_refs) {
        ChangedScope::Skip => None,
        ChangedScope::Files(list) => {
            let ignore_set = build_ignore_set(&config.ignore.paths);
            let filtered = filter_non_ignored_targets(list, stack, opts.repo_root, &ignore_set);
            (!filtered.is_empty()).then_some(filtered)
        }
        ChangedScope::Full if lang_cfg.expand_files && stack.root.is_dir() => {
            let walked =
                walk_stack_files(stack, opts.repo_root, config, &ext_refs, false, false).files;
            (!walked.is_empty()).then_some(walked)
        }
        ChangedScope::Full => Some(vec![".".to_owned()]),
    }
}

fn has_changed_manifest_in_scope(
    stack: &DetectedStack,
    files: &[PathBuf],
    manifests: &[String],
) -> bool {
    let scope_prefix = format!("{}/", stack.scope);
    files.iter().any(|path| {
        let rel = if path.is_absolute() {
            let Ok(stripped) = path.strip_prefix(&stack.root) else {
                return false;
            };
            path_to_posix(stripped)
        } else {
            let norm = path_to_posix(path);
            if stack.scope == "." {
                norm
            } else if let Some(rest) = norm.strip_prefix(&scope_prefix) {
                rest.to_owned()
            } else {
                return false;
            }
        };
        let file_name = rel.rsplit('/').next().unwrap_or(&rel);
        manifests.iter().any(|m| m == file_name || m == &rel)
    })
}

fn build_command_spec(
    template: &[String],
    bin_path: Option<&Path>,
    stack: &DetectedStack,
    repo_root: &Path,
    files_chunk: &[String],
    lang_id: &str,
) -> Result<CommandSpec, Box<Diagnostic>> {
    let crash = |r: &str| Box::new(tool_crash_diagnostic(lang_id, &stack.scope, -1, "", "", r));
    if template.is_empty() {
        return Err(crash("command template is empty"));
    }
    if bin_path.is_none()
        && template
            .iter()
            .any(|t| t != "{files}" && t.contains("{bin}"))
    {
        return Err(crash(
            "command template uses `{bin}` without `[languages.<id>.tool]`",
        ));
    }
    let bin_str = bin_path.map(|p| p.to_string_lossy().into_owned());
    let root_str = stack.root.to_string_lossy().into_owned();
    let cfg_str = repo_root.join("remand.toml").to_string_lossy().into_owned();
    let mut expanded = Vec::with_capacity(template.len().saturating_add(files_chunk.len()));
    let mut program_override = None;
    for (idx, token) in template.iter().enumerate() {
        if token == "{files}" {
            // WHY: Splice paths verbatim without placeholder expansion or shell interpolation.
            expanded.extend(files_chunk.iter().cloned());
            continue;
        }
        if idx == 0 && token == "{bin}" {
            program_override = bin_path.map(Path::to_path_buf);
        }
        let mut val = token
            .replace("{root}", &root_str)
            .replace("{config}", &cfg_str);
        if let Some(bin) = bin_str.as_deref() {
            val = val.replace("{bin}", bin);
        }
        expanded.push(val);
    }
    let Some(first) = expanded.first() else {
        return Err(crash("expanded command is empty"));
    };
    let program = program_override.unwrap_or_else(|| PathBuf::from(first));
    Ok(CommandSpec {
        program,
        args: expanded.into_iter().skip(1).collect(),
        cwd: stack.root.clone(),
        env: Vec::new(),
    })
}

fn summarize_output(stdout: &str, stderr: &str) -> String {
    if !stderr.trim().is_empty() {
        truncate_snippet(stderr, MAX_SNIPPET_CHARS)
    } else if !stdout.trim().is_empty() {
        truncate_snippet(stdout, MAX_SNIPPET_CHARS)
    } else {
        "no output captured".to_owned()
    }
}

fn format_fix_command_display(
    command: &[String],
    lang_cfg: &CustomLanguageConfig,
    lang_id: &str,
) -> String {
    let bin_name = lang_cfg
        .tool
        .as_ref()
        .map(|t| t.bin.as_str())
        .unwrap_or(lang_id);
    command
        .iter()
        .map(|tok| match tok.as_str() {
            "{bin}" => bin_name,
            "{files}" => ".",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" ")
}
