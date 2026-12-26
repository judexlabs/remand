use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use remand_core::config::{RemandConfig, Toggle};

use crate::process::path_to_posix;
use crate::ts_source::{OXLINT_CONFIG_FILES, VITE_CONFIG_FILES};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedStack {
    pub language: String,
    pub root: PathBuf,
    pub scope: String,
}

pub fn detect_stacks(repo_root: &Path, config: &RemandConfig) -> Vec<DetectedStack> {
    let ignore_set = build_ignore_set(&config.ignore.paths);
    let mut manifests_by_lang: BTreeMap<String, BTreeSet<PathBuf>> = BTreeMap::new();
    let mut custom_ext_matched: BTreeSet<String> = BTreeSet::new();
    let active_custom_exts = collect_extension_matchers(config);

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
                .entry(lang.to_owned())
                .or_default()
                .insert(parent.to_path_buf());
        }
        for (id, lang_cfg) in &config.languages.custom {
            if lang_cfg.enabled == Toggle::Disabled {
                continue;
            }
            if !lang_cfg.manifests.is_empty() && lang_cfg.manifests.iter().any(|m| m == file_name) {
                manifests_by_lang
                    .entry(id.clone())
                    .or_default()
                    .insert(parent.to_path_buf());
            }
        }
        for (id, exts) in &active_custom_exts {
            if exts.iter().any(|ext| file_name.ends_with(ext)) {
                custom_ext_matched.insert(id.clone());
            }
        }
    }

    let mut stacks = Vec::new();
    for lang in ["rust", "ts"] {
        let toggle = builtin_toggle(config, lang);
        if toggle == Toggle::Disabled {
            continue;
        }
        let roots = collapse_nested_roots(manifests_by_lang.remove(lang).unwrap_or_default());
        if roots.is_empty() {
            if toggle == Toggle::Enabled {
                stacks.push(build_stack(repo_root, repo_root, lang));
            }
            continue;
        }
        for root in roots {
            stacks.push(build_stack(repo_root, &root, lang));
        }
    }

    for (id, lang_cfg) in &config.languages.custom {
        if lang_cfg.enabled == Toggle::Disabled {
            continue;
        }
        if lang_cfg.manifests.is_empty() {
            if custom_ext_matched.contains(id) || lang_cfg.enabled == Toggle::Enabled {
                stacks.push(build_stack(repo_root, repo_root, id));
            }
            continue;
        }
        let roots = collapse_nested_roots(manifests_by_lang.remove(id).unwrap_or_default());
        if roots.is_empty() {
            if lang_cfg.enabled == Toggle::Enabled {
                stacks.push(build_stack(repo_root, repo_root, id));
            }
            continue;
        }
        for root in roots {
            stacks.push(build_stack(repo_root, &root, id));
        }
    }

    stacks.sort_by(|a, b| {
        (a.scope.as_str(), a.language.as_str()).cmp(&(b.scope.as_str(), b.language.as_str()))
    });
    stacks
}

pub fn has_ancestor_node_modules(stack_root: &Path, repo_root: &Path) -> bool {
    if !stack_root.starts_with(repo_root) {
        return false;
    }
    let mut current = stack_root;
    loop {
        if current.join("node_modules").is_dir() {
            return true;
        }
        if current == repo_root {
            break;
        }
        match current.parent() {
            Some(parent) => current = parent,
            None => break,
        }
    }
    false
}

fn build_stack(repo_root: &Path, root: &Path, lang: &str) -> DetectedStack {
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
    DetectedStack {
        language: lang.to_owned(),
        root: root.to_path_buf(),
        scope,
    }
}

fn builtin_toggle(config: &RemandConfig, lang: &str) -> Toggle {
    match lang {
        "ts" => config.languages.ts.enabled,
        "rust" => config.languages.rust.enabled,
        _ => Toggle::Disabled,
    }
}

fn collect_extension_matchers(config: &RemandConfig) -> Vec<(String, Vec<String>)> {
    config
        .languages
        .custom
        .iter()
        .filter(|(_, cfg)| cfg.enabled != Toggle::Disabled && cfg.manifests.is_empty())
        .map(|(id, cfg)| {
            let exts = cfg
                .extensions
                .iter()
                .filter(|ext| !ext.is_empty())
                .map(|ext| {
                    if ext.starts_with('.') {
                        ext.clone()
                    } else {
                        format!(".{ext}")
                    }
                })
                .collect();
            (id.clone(), exts)
        })
        .collect()
}

fn manifest_languages(file_name: &str) -> Vec<&'static str> {
    let mut langs = Vec::new();
    if file_name == "package.json"
        || file_name == "tsconfig.json"
        || VITE_CONFIG_FILES.contains(&file_name)
        || OXLINT_CONFIG_FILES.contains(&file_name)
    {
        langs.push("ts");
    }
    if file_name == "Cargo.toml" {
        langs.push("rust");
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

#[cfg(test)]
mod tests {
    use remand_core::config::{CustomLanguageConfig, RemandConfig, Toggle};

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
    fn non_js_repo_with_readme_json_and_yaml_does_not_detect_ts() {
        let tmp = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let root = tmp.path();
        write_fixture(root, "Cargo.toml", "[package]\nname = \"demo\"\n");
        write_fixture(root, "src/lib.rs", "pub fn ok() {}\n");
        write_fixture(root, "README.md", "# demo\n");
        write_fixture(root, "config.json", r#"{"ok":true}"#);
        write_fixture(root, ".github/workflows/ci.yml", "name: ci\n");

        let stacks = detect_stacks(root, &RemandConfig::default());
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].language, "rust");
        assert_eq!(stacks[0].scope, ".");
    }

    #[test]
    fn detect_stacks_activates_custom_language_from_extensions_when_manifests_empty() {
        let tmp = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let root = tmp.path();
        write_fixture(root, "fixtures/ignored.sql", "SELECT 1;\n");

        let mut cfg = RemandConfig::default();
        cfg.languages.custom.insert(
            "sql".to_owned(),
            CustomLanguageConfig {
                enabled: Toggle::Auto,
                extensions: vec![".sql".to_owned()],
                manifests: Vec::new(),
                ..CustomLanguageConfig::default()
            },
        );
        assert!(detect_stacks(root, &cfg).is_empty());

        write_fixture(root, "migrations/001.sql", "CREATE TABLE t (id INT);\n");
        write_fixture(root, "db/seed.sql", "INSERT INTO t VALUES (1);\n");
        let stacks = detect_stacks(root, &cfg);
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].language, "sql");
        assert_eq!(stacks[0].root, root);
        assert_eq!(stacks[0].scope, ".");

        cfg.languages.custom.insert(
            "hcl".to_owned(),
            CustomLanguageConfig {
                enabled: Toggle::Auto,
                extensions: vec![".tf".to_owned()],
                manifests: vec!["main.tf".to_owned()],
                ..CustomLanguageConfig::default()
            },
        );
        write_fixture(root, "infra/vars.tf", "variable \"x\" {}\n");
        let after_non_manifest = detect_stacks(root, &cfg);
        assert!(!after_non_manifest.iter().any(|s| s.language == "hcl"));

        write_fixture(root, "infra/main.tf", "terraform {}\n");
        let after_manifest = detect_stacks(root, &cfg);
        assert!(
            after_manifest
                .iter()
                .any(|s| s.language == "hcl" && s.scope == "infra")
        );
    }

    #[test]
    fn has_ancestor_node_modules_finds_root_node_modules_for_monorepo_subpackage() {
        let tmp = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let repo_root = tmp.path().join("repo");
        let subpkg = repo_root.join("packages/web");
        if let Err(err) = std::fs::create_dir_all(&subpkg) {
            panic!("mkdir failed: {err}");
        }
        assert!(!has_ancestor_node_modules(&subpkg, &repo_root));

        if let Err(err) = std::fs::create_dir_all(repo_root.join("node_modules")) {
            panic!("mkdir failed: {err}");
        }
        assert!(has_ancestor_node_modules(&subpkg, &repo_root));

        let outside = tmp.path().join("outside");
        if let Err(err) = std::fs::create_dir_all(outside.join("node_modules")) {
            panic!("mkdir failed: {err}");
        }
        assert!(!has_ancestor_node_modules(&outside, &repo_root));
    }

    #[test]
    fn detect_stacks_accepts_oxlintrc_and_rejects_vite_config_backup() {
        let tmp = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let root = tmp.path();
        write_fixture(root, "backup/vite.config.ts.bak", "export default {};\n");
        let after_bak = detect_stacks(root, &RemandConfig::default());
        assert!(
            !after_bak.iter().any(|s| s.language == "ts"),
            "vite.config.ts.bak must not trigger ts detection: {after_bak:?}"
        );

        write_fixture(root, "ox-only/.oxlintrc.json", "{}\n");
        let after_oxlintrc = detect_stacks(root, &RemandConfig::default());
        assert!(
            after_oxlintrc
                .iter()
                .any(|s| s.language == "ts" && s.scope == "ox-only"),
            "expected .oxlintrc.json to trigger ts detection: {after_oxlintrc:?}"
        );
    }
}
