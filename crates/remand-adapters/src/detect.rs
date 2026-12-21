use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use remand_core::config::{RemandConfig, Toggle};

use crate::DetectedStack;
use crate::process::path_to_posix;

const SKIPPED_DIRS: &[&str] = &[
    ".git",
    ".remand",
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    "dist",
    "build",
];

const JS_CONFIG_PREFIXES: &[&str] = &["vite.config.", "eslint.config.", ".oxlintrc"];
const TS_SOURCE_EXTS: &[&str] = &[".ts", ".tsx", ".js", ".jsx", ".mts", ".cts", ".mjs", ".cjs"];
const TS_TEST_SUFFIXES: &[&str] = &[
    ".test.ts",
    ".test.tsx",
    ".test.js",
    ".test.jsx",
    ".test.mts",
    ".test.cts",
    ".test.mjs",
    ".test.cjs",
    ".spec.ts",
    ".spec.tsx",
    ".spec.js",
    ".spec.jsx",
    ".spec.mts",
    ".spec.cts",
    ".spec.mjs",
    ".spec.cjs",
];

pub fn detect_stacks(repo_root: &Path, config: &RemandConfig) -> Vec<DetectedStack> {
    let ignore_set = build_ignore_set(&config.ignore.paths);
    let mut manifests_by_lang: BTreeMap<&'static str, BTreeSet<PathBuf>> = BTreeMap::new();

    let mut walker = WalkBuilder::new(repo_root);
    walker
        .hidden(false)
        .parents(false)
        .ignore(true)
        .git_ignore(true)
        .git_exclude(true)
        .git_global(false)
        .require_git(false);

    let root_owned = repo_root.to_path_buf();
    let dir_ignore = ignore_set.clone();
    walker.filter_entry(move |entry| {
        if entry.depth() == 0 {
            return true;
        }
        let Ok(rel) = entry.path().strip_prefix(&root_owned) else {
            return true;
        };
        let rel_norm = path_to_posix(rel);
        !is_skipped_path(
            &rel_norm,
            entry.file_type().is_some_and(|ft| ft.is_dir()),
            &dir_ignore,
        )
    });

    for result in walker.build() {
        let Ok(entry) = result else {
            continue;
        };
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(repo_root) else {
            continue;
        };
        let rel_norm = path_to_posix(rel);
        if ignore_set.is_match(&rel_norm) {
            continue;
        }
        let Some(file_name) = entry.file_name().to_str() else {
            continue;
        };
        let Some(parent) = entry.path().parent() else {
            continue;
        };

        for lang in manifest_languages(file_name) {
            manifests_by_lang
                .entry(lang)
                .or_default()
                .insert(parent.to_path_buf());
        }
    }

    let mut stacks = Vec::new();
    for lang in ["go", "python", "rust", "ts"] {
        let toggle = adapter_toggle(config, lang);
        if toggle == Toggle::Disabled {
            continue;
        }

        let roots = collapse_nested_roots(manifests_by_lang.remove(lang).unwrap_or_default());
        if roots.is_empty() {
            if toggle == Toggle::Enabled {
                stacks.push(build_stack(repo_root, repo_root, lang, &ignore_set));
            }
            continue;
        }

        for root in roots {
            stacks.push(build_stack(repo_root, &root, lang, &ignore_set));
        }
    }

    stacks.sort_by(|a, b| {
        (a.scope.as_str(), a.language.as_str()).cmp(&(b.scope.as_str(), b.language.as_str()))
    });
    stacks
}

pub fn detect_remand_lint_active(root: &Path) -> bool {
    if package_json_mentions(root, "remand-lint") {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return false;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        let matches_cfg = JS_CONFIG_PREFIXES
            .iter()
            .any(|prefix| name_str.starts_with(prefix));
        if matches_cfg
            && let Ok(content) = std::fs::read_to_string(entry.path())
            && content.contains("remand-lint")
        {
            return true;
        }
    }
    false
}

pub fn detect_vp_project(root: &Path) -> bool {
    if package_json_mentions(root, "vite-plus") {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return false;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with("vite.config.")
            && let Ok(content) = std::fs::read_to_string(entry.path())
            && content.contains("vite-plus")
        {
            return true;
        }
    }
    false
}

fn build_stack(repo_root: &Path, root: &Path, lang: &str, ignore_set: &GlobSet) -> DetectedStack {
    let scope = match root.strip_prefix(repo_root) {
        Ok(rel) => {
            let norm = path_to_posix(rel);
            if norm.is_empty() {
                ".".to_owned()
            } else {
                norm
            }
        }
        Err(_) => ".".to_owned(),
    };
    let has_tests = detect_has_tests(root, lang, ignore_set);
    let remand_lint_active = lang == "ts" && detect_remand_lint_active(root);
    DetectedStack {
        language: lang.to_owned(),
        root: root.to_path_buf(),
        scope,
        has_tests,
        remand_lint_active,
    }
}

fn adapter_toggle(config: &RemandConfig, lang: &str) -> Toggle {
    match lang {
        "ts" => config.adapters.ts.enabled,
        "rust" => config.adapters.rust.enabled,
        "python" => config.adapters.python.enabled,
        "go" => config.adapters.go.enabled,
        _ => Toggle::Disabled,
    }
}

fn manifest_languages(file_name: &str) -> Vec<&'static str> {
    let mut langs = Vec::new();
    if file_name == "package.json"
        || file_name == "tsconfig.json"
        || file_name.starts_with("vite.config.")
    {
        langs.push("ts");
    }
    if file_name == "Cargo.toml" {
        langs.push("rust");
    }
    if matches!(
        file_name,
        "pyproject.toml" | "ruff.toml" | ".ruff.toml" | "requirements.txt" | "setup.py"
    ) {
        langs.push("python");
    }
    if file_name == "go.mod" {
        langs.push("go");
    }
    langs
}

fn collapse_nested_roots(candidates: BTreeSet<PathBuf>) -> Vec<PathBuf> {
    let mut kept: Vec<PathBuf> = Vec::new();
    let mut sorted: Vec<PathBuf> = candidates.into_iter().collect();
    sorted.sort_by_key(|path| path.components().count());

    for candidate in sorted {
        let nested = kept.iter().any(|parent| candidate.starts_with(parent));
        if !nested {
            kept.push(candidate);
        }
    }
    kept
}

fn package_json_mentions(root: &Path, needle: &str) -> bool {
    let pkg_path = root.join("package.json");
    let Ok(raw) = std::fs::read_to_string(pkg_path) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    let sections = [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
        "scripts",
        "oxlint",
        "eslintConfig",
        "lint",
    ];
    sections.iter().any(|section| {
        value
            .get(*section)
            .is_some_and(|node| node.to_string().contains(needle))
    })
}

fn detect_has_tests(stack_root: &Path, lang: &str, ignore_set: &GlobSet) -> bool {
    let mut walker = WalkBuilder::new(stack_root);
    walker
        .hidden(false)
        .parents(false)
        .ignore(true)
        .git_ignore(true)
        .git_exclude(true)
        .git_global(false)
        .require_git(false);

    let root_owned = stack_root.to_path_buf();
    let dir_ignore = ignore_set.clone();
    walker.filter_entry(move |entry| {
        if entry.depth() == 0 {
            return true;
        }
        let Ok(rel) = entry.path().strip_prefix(&root_owned) else {
            return true;
        };
        let rel_norm = path_to_posix(rel);
        !is_skipped_path(
            &rel_norm,
            entry.file_type().is_some_and(|ft| ft.is_dir()),
            &dir_ignore,
        )
    });

    for result in walker.build() {
        let Ok(entry) = result else {
            continue;
        };
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(stack_root) else {
            continue;
        };
        let rel_norm = path_to_posix(rel);
        if ignore_set.is_match(&rel_norm) {
            continue;
        }
        if is_test_file(lang, &rel_norm, entry.path()) {
            return true;
        }
    }
    false
}

fn is_test_file(lang: &str, rel_norm: &str, full_path: &Path) -> bool {
    let file_name = rel_norm.rsplit('/').next().unwrap_or(rel_norm);
    match lang {
        "ts" => {
            TS_TEST_SUFFIXES
                .iter()
                .any(|suffix| file_name.ends_with(suffix))
                || (TS_SOURCE_EXTS.iter().any(|ext| file_name.ends_with(ext))
                    && (has_dir_segment(rel_norm, "__tests__")
                        || has_dir_segment(rel_norm, "tests")))
        }
        "rust" => {
            (file_name.ends_with(".rs") && has_dir_segment(rel_norm, "tests"))
                || (file_name.ends_with(".rs")
                    && std::fs::read_to_string(full_path).is_ok_and(|src| {
                        src.contains("#[test]")
                            || src.contains("#[tokio::test]")
                            || src.contains("#[cfg(test)]")
                    }))
        }
        "python" => {
            file_name.ends_with(".py")
                && (file_name.starts_with("test_")
                    || file_name.ends_with("_test.py")
                    || has_dir_segment(rel_norm, "tests"))
        }
        "go" => file_name.ends_with("_test.go"),
        _ => false,
    }
}

fn has_dir_segment(rel_norm: &str, segment: &str) -> bool {
    rel_norm.rsplit('/').skip(1).any(|part| part == segment)
}

fn build_ignore_set(ignore_paths: &[String]) -> GlobSet {
    let mut builder = GlobSetBuilder::new();
    for raw in ignore_paths {
        let normalized = raw.replace('\\', "/");
        let pattern = normalized.strip_prefix("./").unwrap_or(&normalized);
        if let Ok(glob) = Glob::new(pattern) {
            builder.add(glob);
        }
    }
    builder.build().unwrap_or_else(|_| GlobSet::empty())
}

fn is_skipped_path(rel_norm: &str, is_dir: bool, ignore_set: &GlobSet) -> bool {
    if is_dir
        && SKIPPED_DIRS
            .iter()
            .any(|dir| rel_norm == *dir || rel_norm.ends_with(&format!("/{dir}")))
    {
        return true;
    }
    if ignore_set.is_match(rel_norm) {
        return true;
    }
    if is_dir && ignore_set.is_match(format!("{rel_norm}/__probe__")) {
        return true;
    }
    false
}
