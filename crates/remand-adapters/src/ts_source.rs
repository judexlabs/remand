use std::path::{Path, PathBuf};

use remand_core::config::{RemandConfig, TsSource};
use serde_json::Value;

use crate::DetectedStack;
use crate::process::CommandRunner;
use crate::tools::ToolResolution;

pub(crate) const VITE_CONFIG_FILES: &[&str] = &[
    "vite.config.ts",
    "vite.config.mts",
    "vite.config.cts",
    "vite.config.js",
    "vite.config.mjs",
    "vite.config.cjs",
];

pub(crate) const OXLINT_CONFIG_FILES: &[&str] =
    &[".oxlintrc.json", ".oxlintrc.jsonc", "oxlint.config.ts"];
const OXFMT_CONFIG_FILES: &[&str] = &[".oxfmtrc.json", ".oxfmtrc.jsonc"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TsSources {
    pub lint: TsRunner,
    pub fmt: TsRunner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TsRunner {
    Managed,
    Native {
        program: PathBuf,
        prefix_args: Vec<String>,
        label: String,
    },
    NativeMissing {
        tool: String,
    },
}

struct ResolveKindSpec<'a> {
    source: TsSource,
    explicit_cmd: Option<&'a [String]>,
    has_vite_plus: bool,
    vp_cmd: &'a [&'a str],
    config_files: &'a [&'a str],
    default_cmd: &'a [&'a str],
    missing_hint: &'a str,
}

pub(crate) fn resolve_ts_sources<R: CommandRunner>(
    stack: &DetectedStack,
    config: &RemandConfig,
    repo_root: &Path,
    runner: &R,
) -> TsSources {
    let has_vite_plus = detect_vite_plus(&stack.root);
    let source = config.languages.ts.source;

    let lint = resolve_kind(
        stack,
        repo_root,
        runner,
        &ResolveKindSpec {
            source,
            explicit_cmd: config.languages.ts.lint_command.as_deref(),
            has_vite_plus,
            vp_cmd: &["vp", "lint"],
            config_files: OXLINT_CONFIG_FILES,
            default_cmd: &["oxlint"],
            missing_hint: "vite-plus/.oxlintrc.json or languages.ts.lint_command",
        },
    );

    let fmt = resolve_kind(
        stack,
        repo_root,
        runner,
        &ResolveKindSpec {
            source,
            explicit_cmd: config.languages.ts.fmt_command.as_deref(),
            has_vite_plus,
            vp_cmd: &["vp", "fmt"],
            config_files: OXFMT_CONFIG_FILES,
            default_cmd: &["oxfmt"],
            missing_hint: "vite-plus/.oxfmtrc.json or languages.ts.fmt_command",
        },
    );

    TsSources { lint, fmt }
}

fn resolve_kind<R: CommandRunner>(
    stack: &DetectedStack,
    repo_root: &Path,
    runner: &R,
    spec: &ResolveKindSpec<'_>,
) -> TsRunner {
    if let Some(argv) = spec.explicit_cmd {
        return resolve_argv(argv, stack, repo_root, runner);
    }
    if spec.source == TsSource::Managed {
        return TsRunner::Managed;
    }
    if spec.has_vite_plus {
        let owned: Vec<String> = spec.vp_cmd.iter().map(|s| (*s).to_owned()).collect();
        return resolve_argv(&owned, stack, repo_root, runner);
    }
    if has_any_file(&stack.root, spec.config_files) {
        let owned: Vec<String> = spec.default_cmd.iter().map(|s| (*s).to_owned()).collect();
        return resolve_argv(&owned, stack, repo_root, runner);
    }
    if spec.source == TsSource::Native {
        return TsRunner::NativeMissing {
            tool: spec.missing_hint.to_owned(),
        };
    }
    TsRunner::Managed
}

fn detect_vite_plus(stack_root: &Path) -> bool {
    if !has_any_file(stack_root, VITE_CONFIG_FILES) {
        return false;
    }
    let Ok(raw) = std::fs::read_to_string(stack_root.join("package.json")) else {
        return false;
    };
    let Ok(doc) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    ["dependencies", "devDependencies"].iter().any(|section| {
        doc.get(*section)
            .and_then(Value::as_object)
            .is_some_and(|map| map.contains_key("vite-plus"))
    })
}

fn has_any_file(root: &Path, candidates: &[&str]) -> bool {
    candidates.iter().any(|name| root.join(name).is_file())
}

fn resolve_argv<R: CommandRunner>(
    argv: &[String],
    stack: &DetectedStack,
    repo_root: &Path,
    runner: &R,
) -> TsRunner {
    let Some((first, rest)) = argv.split_first() else {
        return TsRunner::NativeMissing {
            tool: "empty command".to_owned(),
        };
    };
    let label = argv.join(" ");
    let prefix_args = rest.to_vec();

    let has_sep = first.contains('/') || (cfg!(windows) && first.contains('\\'));
    if has_sep {
        let path = Path::new(first);
        let resolved = if path.is_absolute() {
            path.to_path_buf()
        } else {
            stack.root.join(path)
        };
        if resolved.is_file() || runner.exists(&resolved, &stack.root) {
            return TsRunner::Native {
                program: resolved,
                prefix_args,
                label,
            };
        }
        return TsRunner::NativeMissing {
            tool: first.clone(),
        };
    }

    if let Some(bin_path) = find_local_node_bin(&stack.root, repo_root, first) {
        return TsRunner::Native {
            program: bin_path,
            prefix_args,
            label,
        };
    }
    if runner.exists(Path::new(first), &stack.root) {
        return TsRunner::Native {
            program: PathBuf::from(first),
            prefix_args,
            label,
        };
    }
    TsRunner::NativeMissing {
        tool: first.clone(),
    }
}

fn find_local_node_bin(stack_root: &Path, repo_root: &Path, name: &str) -> Option<PathBuf> {
    let candidates: Vec<String> = if cfg!(windows) {
        vec![
            format!("{name}.exe"),
            format!("{name}.cmd"),
            name.to_owned(),
        ]
    } else {
        vec![name.to_owned()]
    };
    let mut current = stack_root;
    let bounded = stack_root.starts_with(repo_root);
    loop {
        let bin_dir = current.join("node_modules").join(".bin");
        for cand in &candidates {
            let full = bin_dir.join(cand);
            if full.is_file() {
                return Some(full);
            }
        }
        if !bounded || current == repo_root {
            break;
        }
        match current.parent() {
            Some(parent) => current = parent,
            None => break,
        }
    }
    None
}

pub(crate) fn oxfmt_bin_path(oxc_tool: &ToolResolution) -> PathBuf {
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

pub(crate) fn tsgolint_path(oxc_tool: &ToolResolution) -> PathBuf {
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

pub(crate) fn oxlint_ignore_patterns_for_scope(
    ignore_paths: &[String],
    scope: &str,
) -> Vec<String> {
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
