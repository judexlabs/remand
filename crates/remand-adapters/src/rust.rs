use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;

use crate::process::{
    ChangedScope, CommandRunner, SystemCommandRunner, changed_scope_for_stack,
    chunk_paths_for_argv, missing_tool_diagnostic, run_spec, tool_crash_diagnostic,
};
use crate::rust_parse::parse_cargo_fmt_check;
pub use crate::rust_parse::parse_clippy_json;
use crate::tools::{SystemToolProvisioner, ToolId, ToolProvisioner};
use crate::{
    AdapterCheckOutput, AdapterRunOptions, DetectedStack, LanguageAdapter, MAX_ARGV_BYTES,
    build_ignore_set, filter_non_ignored_targets, tool_error_diagnostics, walk_stack_files,
};

const RUST_TRIGGER_SUFFIXES: &[&str] = &[".rs", "Cargo.toml", "Cargo.lock"];

pub struct RustAdapter<
    R: CommandRunner = SystemCommandRunner,
    P: ToolProvisioner = SystemToolProvisioner,
> {
    runner: R,
    tools: P,
}

impl Default for RustAdapter<SystemCommandRunner, SystemToolProvisioner> {
    fn default() -> Self {
        Self::new()
    }
}

impl RustAdapter<SystemCommandRunner, SystemToolProvisioner> {
    pub fn new() -> Self {
        Self {
            runner: SystemCommandRunner,
            tools: SystemToolProvisioner::new(),
        }
    }
}

impl<R: CommandRunner, P: ToolProvisioner> RustAdapter<R, P> {
    pub fn with_runner_and_tools(runner: R, tools: P) -> Self {
        Self { runner, tools }
    }

    pub fn runner(&self) -> &R {
        &self.runner
    }

    pub fn tools(&self) -> &P {
        &self.tools
    }

    fn run_cargo_fmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
        offline: bool,
    ) -> Vec<Diagnostic> {
        let cargo_tool = match self.tools.resolve(&ToolId::Cargo, config, offline) {
            Ok(tool) => tool,
            Err(err) => return tool_error_diagnostics("rust", &stack.scope, config, &err),
        };
        let mut args = vec!["fmt".to_owned(), "--all".to_owned()];
        if check_only {
            args.push("--".to_owned());
            args.push("--check".to_owned());
        }
        match run_spec(&self.runner, cargo_tool.bin_path, args, &stack.root) {
            Ok(out) if out.status == 0 => Vec::new(),
            Ok(out) if check_only => parse_cargo_fmt_check(
                &out.stdout,
                &out.stderr,
                out.status,
                &stack.root,
                &stack.scope,
                "cargo fmt --all",
            ),
            Ok(out) => vec![tool_crash_diagnostic(
                "cargo fmt",
                &stack.scope,
                out.status,
                &out.stdout,
                &out.stderr,
                "cargo fmt exited non-zero",
            )],
            Err(err) => vec![tool_crash_diagnostic(
                "cargo fmt",
                &stack.scope,
                -1,
                "",
                &err.to_string(),
                "failed to launch cargo fmt",
            )],
        }
    }

    fn run_rustfmt_on_files(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
        files: &[String],
    ) -> Vec<Diagnostic> {
        if !self.runner.exists(Path::new("rustfmt"), &stack.root) {
            return missing_tool_diagnostic("rust", "rustfmt", &stack.scope, config)
                .into_iter()
                .collect();
        }
        let mut by_edition: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for rel in files {
            let edition = resolve_rust_edition(&stack.root.join(rel), &stack.root);
            by_edition.entry(edition).or_default().push(rel.clone());
        }

        let mut diagnostics = Vec::new();
        for (edition, edition_files) in by_edition {
            for chunk in chunk_paths_for_argv(&edition_files, MAX_ARGV_BYTES) {
                let mut args = vec!["--edition".to_owned(), edition.clone()];
                if check_only {
                    args.push("--check".to_owned());
                }
                args.extend(chunk);

                match run_spec(&self.runner, PathBuf::from("rustfmt"), args, &stack.root) {
                    Ok(out) if out.status == 0 => {}
                    Ok(out) if check_only => diagnostics.extend(parse_cargo_fmt_check(
                        &out.stdout,
                        &out.stderr,
                        out.status,
                        &stack.root,
                        &stack.scope,
                        "rustfmt",
                    )),
                    Ok(out) => diagnostics.push(tool_crash_diagnostic(
                        "rustfmt",
                        &stack.scope,
                        out.status,
                        &out.stdout,
                        &out.stderr,
                        "rustfmt exited non-zero",
                    )),
                    Err(err) => diagnostics.push(tool_crash_diagnostic(
                        "rustfmt",
                        &stack.scope,
                        -1,
                        "",
                        &err.to_string(),
                        "failed to launch rustfmt",
                    )),
                }
            }
        }
        diagnostics
    }
}

impl<R: CommandRunner, P: ToolProvisioner> LanguageAdapter for RustAdapter<R, P> {
    fn language(&self) -> &str {
        "rust"
    }

    fn lint(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        opts: &AdapterRunOptions<'_>,
    ) -> AdapterCheckOutput {
        if matches!(
            changed_scope_for_stack(stack, opts.changed_files, RUST_TRIGGER_SUFFIXES),
            ChangedScope::Skip
        ) {
            return AdapterCheckOutput::default();
        }
        let cargo_tool = match self.tools.resolve(&ToolId::Cargo, config, opts.offline) {
            Ok(tool) => tool,
            Err(err) => {
                return AdapterCheckOutput {
                    diagnostics: tool_error_diagnostics("rust", &stack.scope, config, &err),
                    ..AdapterCheckOutput::default()
                };
            }
        };

        // WHY: Never pass `--fix` to `cargo clippy`; it can leave partial edits and rebuild churn.
        let mut args = vec!["clippy".to_owned()];
        if is_cargo_workspace(&stack.root) {
            args.push("--workspace".to_owned());
        }
        args.extend([
            "--all-targets".to_owned(),
            "--message-format=json".to_owned(),
        ]);

        let diagnostics = match run_spec(&self.runner, cargo_tool.bin_path, args, &stack.root) {
            Ok(out) => {
                if out.stdout.trim().is_empty() && out.status != 0 {
                    vec![tool_crash_diagnostic(
                        "cargo clippy",
                        &stack.scope,
                        out.status,
                        &out.stdout,
                        &out.stderr,
                        "clippy exited non-zero with empty stdout",
                    )]
                } else {
                    match parse_clippy_json(&out.stdout, &stack.root, &stack.scope) {
                        Ok(list) if !list.is_empty() || out.status == 0 => list,
                        Ok(_) => vec![tool_crash_diagnostic(
                            "cargo clippy",
                            &stack.scope,
                            out.status,
                            &out.stdout,
                            &out.stderr,
                            "clippy exited non-zero without emitting diagnostics",
                        )],
                        Err(reason) => vec![tool_crash_diagnostic(
                            "cargo clippy",
                            &stack.scope,
                            out.status,
                            &out.stdout,
                            &out.stderr,
                            &reason,
                        )],
                    }
                }
            }
            Err(err) => vec![tool_crash_diagnostic(
                "cargo clippy",
                &stack.scope,
                -1,
                "",
                &err.to_string(),
                "failed to launch cargo clippy",
            )],
        };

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
        if !config.languages.rust.fmt {
            return Vec::new();
        }
        match changed_scope_for_stack(stack, opts.changed_files, RUST_TRIGGER_SUFFIXES) {
            ChangedScope::Skip => Vec::new(),
            ChangedScope::Files(list) => {
                let ignore_set = build_ignore_set(&config.ignore.paths);
                let rs_files: Vec<String> =
                    filter_non_ignored_targets(list, stack, opts.repo_root, &ignore_set)
                        .into_iter()
                        .filter(|p| p.ends_with(".rs"))
                        .collect();
                if rs_files.is_empty() {
                    return Vec::new();
                }
                self.run_rustfmt_on_files(stack, config, check_only, &rs_files)
            }
            ChangedScope::Full => {
                let walked = walk_stack_files(stack, opts.repo_root, config, &[".rs"], true, false);
                if walked.saw_ignored {
                    if walked.files.is_empty() {
                        return Vec::new();
                    }
                    self.run_rustfmt_on_files(stack, config, check_only, &walked.files)
                } else {
                    self.run_cargo_fmt(stack, config, check_only, opts.offline)
                }
            }
        }
    }
}

fn is_cargo_workspace(root: &Path) -> bool {
    std::fs::read_to_string(root.join("Cargo.toml")).is_ok_and(|content| {
        content.lines().any(|line| {
            let trimmed = line.trim();
            trimmed == "[workspace]" || trimmed.starts_with("[workspace.")
        })
    })
}

enum PackageEdition {
    Found(String),
    Workspace,
    MissingKey,
    NoSection,
}

fn resolve_rust_edition(file_abs: &Path, stack_root: &Path) -> String {
    let mut needs_workspace = false;
    let mut current = file_abs.parent();
    while let Some(dir) = current {
        let manifest = dir.join("Cargo.toml");
        if manifest.is_file()
            && let Ok(content) = std::fs::read_to_string(&manifest)
        {
            if !needs_workspace {
                match read_package_edition(&content) {
                    PackageEdition::Found(ed) => return ed,
                    PackageEdition::Workspace => needs_workspace = true,
                    // WHY: In Cargo, a `[package]` section without `edition` defaults to 2015
                    // rather than inheriting the workspace root edition.
                    PackageEdition::MissingKey => return "2015".to_owned(),
                    PackageEdition::NoSection => {}
                }
            }
            if needs_workspace && let Some(ed) = read_workspace_package_edition(&content) {
                return ed;
            }
        }
        if dir == stack_root {
            break;
        }
        current = dir.parent();
    }
    if needs_workspace
        && let Ok(root_content) = std::fs::read_to_string(stack_root.join("Cargo.toml"))
        && let Some(ed) = read_workspace_package_edition(&root_content)
    {
        return ed;
    }
    "2015".to_owned()
}

fn read_package_edition(content: &str) -> PackageEdition {
    let mut saw_package = false;
    let mut section = String::new();
    for raw_line in content.lines() {
        let without_comment = raw_line.split('#').next().unwrap_or("").trim();
        if without_comment.is_empty() {
            continue;
        }
        if let Some(header) = without_comment
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
        {
            section = header.trim().to_owned();
            if section == "package" {
                saw_package = true;
            }
            continue;
        }
        if section != "package" {
            continue;
        }
        let Some((key, val)) = without_comment.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        if key == "edition.workspace" && val == "true" {
            return PackageEdition::Workspace;
        }
        if key == "edition" {
            if val.contains("workspace") && val.contains("true") {
                return PackageEdition::Workspace;
            }
            let unquoted = val.trim_matches('"').trim_matches('\'');
            if !unquoted.is_empty() {
                return PackageEdition::Found(unquoted.to_owned());
            }
        }
    }
    if saw_package {
        PackageEdition::MissingKey
    } else {
        PackageEdition::NoSection
    }
}

fn read_workspace_package_edition(content: &str) -> Option<String> {
    let mut section = String::new();
    for raw_line in content.lines() {
        let without_comment = raw_line.split('#').next().unwrap_or("").trim();
        if without_comment.is_empty() {
            continue;
        }
        if let Some(header) = without_comment
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
        {
            section = header.trim().to_owned();
            continue;
        }
        if section != "workspace.package" {
            continue;
        }
        let Some((key, val)) = without_comment.split_once('=') else {
            continue;
        };
        if key.trim() == "edition" {
            let unquoted = val.trim().trim_matches('"').trim_matches('\'');
            if !unquoted.is_empty() {
                return Some(unquoted.to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_fixture(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent()
            && let Err(err) = std::fs::create_dir_all(parent)
        {
            panic!("mkdir failed for {}: {err}", parent.display());
        }
        if let Err(err) = std::fs::write(&path, content) {
            panic!("write failed for {}: {err}", path.display());
        }
    }

    #[test]
    fn resolve_rust_edition_defaults_to_2015_when_member_package_omits_edition() {
        let tmp = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let root = tmp.path();
        write_fixture(
            root,
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nedition = \"2024\"\n",
        );
        write_fixture(
            root,
            "crates/legacy/Cargo.toml",
            "[package]\nname = \"legacy\"\n",
        );
        write_fixture(root, "crates/legacy/src/lib.rs", "pub fn old() {}\n");
        write_fixture(
            root,
            "crates/inherited/Cargo.toml",
            "[package]\nname = \"inherited\"\nedition.workspace = true\n",
        );
        write_fixture(root, "crates/inherited/src/lib.rs", "pub fn cur() {}\n");

        assert_eq!(
            resolve_rust_edition(&root.join("crates/legacy/src/lib.rs"), root),
            "2015"
        );
        assert_eq!(
            resolve_rust_edition(&root.join("crates/inherited/src/lib.rs"), root),
            "2024"
        );
    }
}
