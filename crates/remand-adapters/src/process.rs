use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use remand_core::catalog::{AgentAction, Domain};
use remand_core::config::RemandConfig;
use remand_core::diagnostic::{Diagnostic, compute_fingerprint};

use crate::DetectedStack;

const MAX_SNIPPET_CHARS: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    #[error("command `{program}` not found")]
    NotFound { program: String },
    #[error("failed to execute `{program}`: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
}

pub trait CommandRunner: Send + Sync {
    fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, ProcessError>;
    fn run_streaming(
        &self,
        spec: &CommandSpec,
        on_stderr_line: &mut dyn FnMut(&str),
    ) -> Result<CommandOutput, ProcessError> {
        let _ = on_stderr_line;
        self.run(spec)
    }
    fn exists(&self, program: &Path, cwd: &Path) -> bool;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, ProcessError> {
        let output = Command::new(&spec.program)
            .args(&spec.args)
            .current_dir(&spec.cwd)
            .envs(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .output()
            .map_err(|source| {
                let program = spec.program.display().to_string();
                if source.kind() == ErrorKind::NotFound {
                    ProcessError::NotFound { program }
                } else {
                    ProcessError::Spawn { program, source }
                }
            })?;

        Ok(CommandOutput {
            status: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    fn run_streaming(
        &self,
        spec: &CommandSpec,
        on_stderr_line: &mut dyn FnMut(&str),
    ) -> Result<CommandOutput, ProcessError> {
        crate::stream::run_command_streaming(spec, on_stderr_line)
    }

    fn exists(&self, program: &Path, cwd: &Path) -> bool {
        if program.components().count() > 1 {
            let candidate = if program.is_absolute() {
                program.to_path_buf()
            } else {
                cwd.join(program)
            };
            return is_executable_file(&candidate);
        }

        let Some(paths) = std::env::var_os("PATH") else {
            return false;
        };
        for dir in std::env::split_paths(&paths) {
            if is_executable_file(&dir.join(program)) {
                return true;
            }
        }
        false
    }
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::metadata(path) {
        Ok(meta) => meta.is_file() && (meta.permissions().mode() & 0o111 != 0),
        Err(_) => false,
    }
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    path.is_file()
}

pub fn run_spec(
    runner: &dyn CommandRunner,
    program: PathBuf,
    args: Vec<String>,
    cwd: &Path,
) -> Result<CommandOutput, ProcessError> {
    run_spec_with_env(runner, program, args, cwd, Vec::new())
}

pub fn run_spec_with_env(
    runner: &dyn CommandRunner,
    program: PathBuf,
    args: Vec<String>,
    cwd: &Path,
    env: Vec<(String, String)>,
) -> Result<CommandOutput, ProcessError> {
    runner.run(&CommandSpec {
        program,
        args,
        cwd: cwd.to_path_buf(),
        env,
    })
}

pub fn missing_tool_diagnostic(
    language: &str,
    tool: &str,
    scope: &str,
    config: &RemandConfig,
) -> Option<Diagnostic> {
    if !config.gate.fail_on_missing_tool {
        return None;
    }
    Diagnostic::from_catalog(
        "RMD-ENV-001",
        scope,
        1,
        1,
        format!(
            "{language} adapter requires `{tool}`, which was not found; run `remand tools sync` or provision the required toolchain"
        ),
    )
}

pub struct AdapterDiagnosticInput {
    pub rule_id: String,
    pub domain: Domain,
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub summary: String,
    pub why: String,
    pub fix: String,
    pub do_not: String,
    pub engine: String,
}

pub fn adapter_diagnostic(input: AdapterDiagnosticInput) -> Diagnostic {
    let line = input.line.max(1);
    let col = input.col.max(1);
    let fingerprint = compute_fingerprint(&input.rule_id, &input.file, line, &input.summary);
    Diagnostic {
        rule_id: input.rule_id,
        domain: input.domain,
        action: AgentAction::Fix,
        file: input.file,
        line,
        col,
        end_line: None,
        end_col: None,
        summary: input.summary,
        why: input.why,
        fix: input.fix,
        do_not: input.do_not,
        engine: input.engine,
        fingerprint,
    }
}

pub fn tool_crash_diagnostic(
    tool: &str,
    scope: &str,
    status: i32,
    stdout: &str,
    stderr: &str,
    reason: &str,
) -> Diagnostic {
    let detail = if !stderr.trim().is_empty() {
        truncate_snippet(stderr, MAX_SNIPPET_CHARS)
    } else if !stdout.trim().is_empty() {
        truncate_snippet(stdout, MAX_SNIPPET_CHARS)
    } else {
        "no output captured".to_owned()
    };
    adapter_diagnostic(AdapterDiagnosticInput {
        rule_id: format!("adapter/{tool}/crash"),
        domain: Domain::Integrity,
        file: scope.to_owned(),
        line: 1,
        col: 1,
        summary: format!("`{tool}` failed (exit {status}): {reason} — {detail}"),
        why: format!(
            "A crashed or malformed `{tool}` invocation cannot verify code quality and must not pass silently."
        ),
        fix: format!(
            "Re-run `{tool}` directly to resolve the crash or configuration error, then re-run remand."
        ),
        do_not:
            "Ignore tool crashes, swallow stderr, or treat unparseable output as zero diagnostics."
                .to_owned(),
        engine: format!("remand-adapters:{tool}"),
    })
}

pub fn format_diagnostic(tool: &str, file: &str, line: usize, fix_cmd: &str) -> Diagnostic {
    adapter_diagnostic(AdapterDiagnosticInput {
        rule_id: format!("{tool}/format"),
        domain: Domain::Entropy,
        file: file.to_owned(),
        line,
        col: 1,
        summary: format!("File is not formatted according to `{tool}`"),
        why: "Unformatted code adds noisy diffs and drifts from repository formatting standards."
            .to_owned(),
        fix: format!("Run `{fix_cmd}` (or `remand fmt`) to format the file."),
        do_not: "Reformat unrelated files manually or disable formatter checks.".to_owned(),
        engine: format!("remand-adapters:{tool}"),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangedScope {
    Full,
    Skip,
    Files(Vec<String>),
}

pub fn normalize_diag_path(raw: &str, stack_root: &Path, scope: &str) -> String {
    let raw_path = Path::new(raw);
    let (rel, outside_root) = if raw_path.is_absolute() {
        match raw_path.strip_prefix(stack_root) {
            Ok(stripped) => (path_to_posix(stripped), false),
            Err(_) => (raw.replace('\\', "/"), true),
        }
    } else {
        (path_to_posix(raw_path), false)
    };

    let clean = rel.strip_prefix("./").unwrap_or(&rel);
    if clean.is_empty() {
        return scope.to_owned();
    }
    if scope == "." || outside_root {
        return clean.to_owned();
    }
    let prefix = format!("{scope}/");
    if clean == scope || clean.starts_with(&prefix) {
        clean.to_owned()
    } else {
        format!("{prefix}{clean}")
    }
}

pub fn path_to_posix(path: &Path) -> String {
    let mut parts = Vec::new();
    for component in path.components() {
        if let Component::Normal(segment) = component {
            parts.push(segment.to_string_lossy().into_owned());
        }
    }
    parts.join("/")
}

pub fn truncate_snippet(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let snippet: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{snippet}...")
    } else {
        snippet
    }
}

pub fn chunk_paths_for_argv(paths: &[String], max_bytes: usize) -> Vec<Vec<String>> {
    if paths.is_empty() {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    let mut current = Vec::new();
    let mut current_bytes = 0usize;

    for path in paths {
        let cost = path.len().saturating_add(1);
        if !current.is_empty() && current_bytes.saturating_add(cost) > max_bytes {
            chunks.push(std::mem::take(&mut current));
            current_bytes = 0;
        }
        current_bytes = current_bytes.saturating_add(cost);
        current.push(path.clone());
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

pub fn changed_scope_for_stack(
    stack: &DetectedStack,
    changed_files: Option<&[PathBuf]>,
    extensions: &[&str],
) -> ChangedScope {
    let Some(files) = changed_files else {
        return ChangedScope::Full;
    };
    let mut existing = Vec::new();
    let mut saw_deleted = false;
    let scope_prefix = format!("{}/", stack.scope);

    for path in files {
        let rel = if path.is_absolute() {
            match path.strip_prefix(&stack.root) {
                Ok(stripped) => path_to_posix(stripped),
                Err(_) => continue,
            }
        } else {
            let norm = path_to_posix(path);
            if stack.scope == "." {
                norm
            } else if let Some(rest) = norm.strip_prefix(&scope_prefix) {
                rest.to_owned()
            } else {
                continue;
            }
        };

        if rel.is_empty() {
            continue;
        }
        let file_name = rel.rsplit('/').next().unwrap_or(&rel);
        if is_full_trigger_config(&stack.language, file_name) {
            // WHY: Config or manifest edits can affect every file in the stack even when no source file changed.
            return ChangedScope::Full;
        }
        if !extensions.iter().any(|ext| rel.ends_with(ext)) {
            continue;
        }
        if !stack.root.is_dir() || stack.root.join(&rel).is_file() {
            existing.push(rel);
        } else {
            saw_deleted = true;
        }
    }

    if saw_deleted {
        // WHY: Deleting a source file can break imports or types elsewhere in the stack.
        return ChangedScope::Full;
    }
    if existing.is_empty() {
        return ChangedScope::Skip;
    }
    existing.sort();
    existing.dedup();
    ChangedScope::Files(existing)
}

fn is_full_trigger_config(language: &str, file_name: &str) -> bool {
    match language {
        "ts" => {
            file_name == "package.json"
                || file_name == "tsconfig.json"
                || (file_name.starts_with("tsconfig.") && file_name.ends_with(".json"))
        }
        "python" => file_name == "pyproject.toml",
        "go" => matches!(file_name, "go.mod" | "go.sum"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_diag_path_preserves_scope_for_in_root_abs_and_keeps_outside_abs() {
        let root = Path::new("/repo/apps/web");
        assert_eq!(
            normalize_diag_path("/repo/apps/web/src/index.ts", root, "apps/web"),
            "apps/web/src/index.ts"
        );
        assert_eq!(
            normalize_diag_path("/outside/shared/util.ts", root, "apps/web"),
            "/outside/shared/util.ts"
        );
        assert_eq!(
            normalize_diag_path("/repo/src/lib.rs", Path::new("/repo"), "."),
            "src/lib.rs"
        );
    }

    #[test]
    fn chunk_paths_for_argv_respects_max_bytes_and_preserves_oversized_single_path() {
        assert!(chunk_paths_for_argv(&[], 16).is_empty());
        let paths = vec![
            "a.sql".to_owned(),
            "b.sql".to_owned(),
            "very_long_file_name.sql".to_owned(),
            "c.sql".to_owned(),
        ];
        assert_eq!(
            chunk_paths_for_argv(&paths, 12),
            vec![
                vec!["a.sql".to_owned(), "b.sql".to_owned()],
                vec!["very_long_file_name.sql".to_owned()],
                vec!["c.sql".to_owned()],
            ]
        );
    }

    #[test]
    fn missing_tool_diagnostic_advises_remand_tools_sync() {
        let diag = missing_tool_diagnostic("ts", "oxlint", ".", &RemandConfig::default());
        let Some(diag) = diag else {
            panic!("expected diagnostic");
        };
        assert_eq!(diag.rule_id, "RMD-ENV-001");
        assert!(diag.summary.contains("remand tools sync"));
    }

    #[test]
    fn is_full_trigger_config_ignores_external_linter_dotfiles() {
        assert!(is_full_trigger_config("ts", "package.json"));
        assert!(is_full_trigger_config("ts", "tsconfig.json"));
        assert!(is_full_trigger_config("ts", "tsconfig.build.json"));
        assert!(!is_full_trigger_config("ts", ".oxlintrc.json"));
        assert!(!is_full_trigger_config("ts", "vite.config.ts"));
        assert!(!is_full_trigger_config("ts", "eslint.config.js"));
        assert!(is_full_trigger_config("python", "pyproject.toml"));
        assert!(!is_full_trigger_config("python", "ruff.toml"));
        assert!(!is_full_trigger_config("python", ".ruff.toml"));
        assert!(is_full_trigger_config("go", "go.mod"));
        assert!(is_full_trigger_config("go", "go.sum"));
        assert!(!is_full_trigger_config("go", ".golangci.yml"));
        assert!(!is_full_trigger_config("go", ".golangci.yaml"));
    }
}
