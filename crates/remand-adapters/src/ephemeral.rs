use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use remand_core::catalog::{Engine, RuleCatalog};
use remand_core::config::{CommentScope, RemandConfig, TsPreset};
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::AdapterError;
use crate::tools::ToolResolution;

const RECOMMENDED_RULES: &[&str] = &[
    "remand-lint/no-test-doubles",
    "remand-lint/no-fixed-sleep",
    "remand-lint/no-flake-masking",
    "remand-lint/no-unsignaled-poll",
    "remand-lint/no-conditional-expect",
    "remand-lint/no-silent-catch",
    "remand-lint/no-imported-mutation",
    "remand-lint/no-elapsed-time-bound",
    "remand-lint/no-cold-start-in-test",
    "remand-lint/strict-msw",
];

const STRICT_EXTRA_RULES: &[&str] = &[
    "remand-lint/no-double-type-assertion",
    "remand-lint/no-unsafe-type-escape",
    "remand-lint/contract-comments",
];

const ALL_EXTRA_RULES: &[&str] = &[
    "remand-lint/max-exports-per-module",
    "remand-lint/package-exports",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedTsConfigs {
    pub oxlint_config_path: PathBuf,
    pub oxfmt_config_path: PathBuf,
    pub suppressed_guard_rules: HashSet<String>,
}

pub fn write_ts_ephemeral_configs(
    repo_root: &Path,
    scope: &str,
    config: &RemandConfig,
    oxc_tool: &ToolResolution,
) -> Result<GeneratedTsConfigs, AdapterError> {
    let cache_dir = ensure_cache_dir(repo_root)?;
    let slug = scope_slug(scope);
    let oxlint_config_path = cache_dir.join(format!("{slug}-oxlint.json"));
    let oxfmt_config_path = cache_dir.join(format!("{slug}-oxfmt.json"));

    let mut rules = preset_rules(config.languages.ts.preset);
    for (name, val) in &config.languages.ts.rules {
        rules.insert(
            name.clone(),
            serialize_json_value(val, &format!("languages.ts.rules.{name}"))?,
        );
    }
    if !contract_comments_parity_holds(config) {
        // WHY: `remand-lint/contract-comments` scans whole files with built-in prefixes, so
        // defer to Tree-sitter `RMD-CMT-001` unless scope is `all` and prefixes match defaults.
        rules.insert(
            "remand-lint/contract-comments".to_owned(),
            Value::String("off".to_owned()),
        );
    }

    let suppressed_guard_rules = compute_suppressed_guard_rules(&rules);
    let plugin_path = oxc_tool
        .root_dir
        .join("node_modules")
        .join("@judexlabs")
        .join("remand-lint")
        .join("dist")
        .join("index.js");

    let mut oxlint_doc = Map::new();
    oxlint_doc.insert("categories".to_owned(), json!({ "correctness": "error" }));
    oxlint_doc.insert("ignorePatterns".to_owned(), json!(config.ignore.paths));
    oxlint_doc.insert(
        "jsPlugins".to_owned(),
        json!([{
            "name": "remand-lint",
            "specifier": plugin_path.to_string_lossy().into_owned(),
        }]),
    );
    oxlint_doc.insert(
        "rules".to_owned(),
        Value::Object(rules.into_iter().collect()),
    );

    if !config.languages.ts.overrides.is_empty() {
        let root_posix = canonical_posix_root(repo_root);
        let mut overrides = Vec::with_capacity(config.languages.ts.overrides.len());
        for (idx, entry) in config.languages.ts.overrides.iter().enumerate() {
            let mut override_rules = Map::new();
            for (name, val) in &entry.rules {
                override_rules.insert(
                    name.clone(),
                    serialize_json_value(
                        val,
                        &format!("languages.ts.overrides[{idx}].rules.{name}"),
                    )?,
                );
            }
            let files: Vec<String> = entry
                .files
                .iter()
                .map(|f| anchor_oxlint_override_glob(&root_posix, f))
                .collect();
            overrides.push(json!({
                "files": files,
                "rules": override_rules,
            }));
        }
        oxlint_doc.insert("overrides".to_owned(), Value::Array(overrides));
    }

    let oxlint_encoded =
        serde_json::to_string_pretty(&Value::Object(oxlint_doc)).map_err(|err| {
            AdapterError::Parse {
                tool: "oxlint".to_owned(),
                message: format!("failed to encode ephemeral oxlint config: {err}"),
            }
        })?;
    write_atomic(&oxlint_config_path, &oxlint_encoded)?;

    let fmt_opts = &config.languages.ts.fmt_options;
    let oxfmt_doc = json!({
        "singleQuote": fmt_opts.single_quote,
        "semi": fmt_opts.semi,
        "printWidth": fmt_opts.print_width,
        "tabWidth": fmt_opts.tab_width,
        "trailingComma": fmt_opts.trailing_comma,
        "sortPackageJson": fmt_opts.sort_package_json,
        "ignorePatterns": config.ignore.paths,
    });
    let oxfmt_encoded =
        serde_json::to_string_pretty(&oxfmt_doc).map_err(|err| AdapterError::Parse {
            tool: "oxfmt".to_owned(),
            message: format!("failed to encode ephemeral oxfmt config: {err}"),
        })?;
    write_atomic(&oxfmt_config_path, &oxfmt_encoded)?;

    Ok(GeneratedTsConfigs {
        oxlint_config_path,
        oxfmt_config_path,
        suppressed_guard_rules,
    })
}

pub fn write_python_ephemeral_config(
    repo_root: &Path,
    scope: &str,
    config: &RemandConfig,
) -> Result<PathBuf, AdapterError> {
    let cache_dir = ensure_cache_dir(repo_root)?;
    let slug = scope_slug(scope);
    let ruff_config_path = cache_dir.join(format!("{slug}-ruff.toml"));
    let py = &config.languages.python;

    let mut out = String::new();
    if let Some(line_length) = py.line_length {
        out.push_str(&format!("line-length = {line_length}\n"));
    }
    out.push_str(&format!(
        "exclude = {}\n\n",
        toml_string_array(&config.ignore.paths)
    ));
    out.push_str("[lint]\n");
    out.push_str(&format!("select = {}\n", toml_string_array(&py.select)));
    out.push_str(&format!("ignore = {}\n", toml_string_array(&py.ignore)));

    write_atomic(&ruff_config_path, &out)?;
    Ok(ruff_config_path)
}

fn ensure_cache_dir(repo_root: &Path) -> Result<PathBuf, AdapterError> {
    let cache_dir = repo_root.join(".remand").join("cache");
    std::fs::create_dir_all(&cache_dir).map_err(|source| AdapterError::Io {
        path: cache_dir.clone(),
        source,
    })?;
    Ok(cache_dir)
}

static EPHEMERAL_WRITE_LOCK: Mutex<()> = Mutex::new(());

fn write_atomic(path: &Path, contents: &str) -> Result<(), AdapterError> {
    // WHY: Serialize writes so concurrent read-only lint/fmt threads on one stack never collide on persist.
    let _guard = EPHEMERAL_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if std::fs::read_to_string(path).ok().as_deref() == Some(contents) {
        return Ok(());
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|source| AdapterError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    temp.write_all(contents.as_bytes())
        .map_err(|source| AdapterError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    temp.persist(path).map_err(|err| AdapterError::Io {
        path: path.to_path_buf(),
        source: err.error,
    })?;
    Ok(())
}

fn scope_slug(scope: &str) -> String {
    if scope.is_empty() || scope == "." {
        return "root".to_owned();
    }
    let sanitized: String = scope
        .chars()
        .take(48)
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let digest = Sha256::digest(scope.as_bytes());
    let mut hash = String::with_capacity(8);
    for byte in digest.iter().take(4) {
        hash.push_str(&format!("{byte:02x}"));
    }
    format!("{sanitized}-{hash}")
}

fn preset_rules(preset: TsPreset) -> BTreeMap<String, Value> {
    let mut rules = BTreeMap::new();
    for rule in RECOMMENDED_RULES {
        rules.insert((*rule).to_owned(), Value::String("error".to_owned()));
    }
    if matches!(preset, TsPreset::Strict | TsPreset::All) {
        for rule in STRICT_EXTRA_RULES {
            rules.insert((*rule).to_owned(), Value::String("error".to_owned()));
        }
    }
    if preset == TsPreset::All {
        for rule in ALL_EXTRA_RULES {
            rules.insert((*rule).to_owned(), Value::String("error".to_owned()));
        }
    }
    rules
}

fn contract_comments_parity_holds(config: &RemandConfig) -> bool {
    if config.guards.contract_comments != CommentScope::All {
        return false;
    }
    let defaults = RemandConfig::default();
    normalized_prefixes(&config.guards.allowed_comment_prefixes)
        == normalized_prefixes(&defaults.guards.allowed_comment_prefixes)
}

fn normalized_prefixes(prefixes: &[String]) -> Vec<&str> {
    let mut list: Vec<&str> = prefixes.iter().map(String::as_str).collect();
    list.sort_unstable();
    list.dedup();
    list
}

fn compute_suppressed_guard_rules(rules: &BTreeMap<String, Value>) -> HashSet<String> {
    let mut required_by_guard: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for spec in RuleCatalog::builtin().all() {
        if spec.engine != Engine::RemandLint {
            continue;
        }
        let Some(lint_rule) = spec.lint_rule.as_deref() else {
            continue;
        };
        for target in &spec.supersedes {
            required_by_guard
                .entry(target.as_str())
                .or_default()
                .push(lint_rule);
        }
    }
    required_by_guard
        .into_iter()
        .filter(|(_, lint_rules)| {
            !lint_rules.is_empty()
                && lint_rules.iter().all(|lint_rule| {
                    let key = format!("remand-lint/{lint_rule}");
                    rules.get(&key).is_some_and(is_rule_enabled_error)
                })
        })
        .map(|(guard_id, _)| guard_id.to_owned())
        .collect()
}

fn is_rule_enabled_error(value: &Value) -> bool {
    let severity = match value {
        Value::Array(items) => items.first(),
        other => Some(other),
    };
    match severity {
        Some(Value::String(s)) => s == "error",
        Some(Value::Number(n)) => n.as_u64() == Some(2),
        _ => false,
    }
}

fn canonical_posix_root(repo_root: &Path) -> String {
    let resolved = std::fs::canonicalize(repo_root).unwrap_or_else(|_| repo_root.to_path_buf());
    let raw = resolved.to_string_lossy();
    let stripped = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!("//{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        raw.into_owned()
    };
    stripped.replace('\\', "/").trim_end_matches('/').to_owned()
}

fn anchor_oxlint_override_glob(root_posix: &str, pattern: &str) -> String {
    let normalized = pattern.replace('\\', "/");
    let trimmed = normalized.strip_prefix("./").unwrap_or(&normalized);
    let bytes = trimmed.as_bytes();
    let has_drive_prefix = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if trimmed.is_empty()
        || root_posix.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with('!')
        || trimmed.starts_with("**/")
        || !trimmed.contains('/')
        || has_drive_prefix
    {
        return trimmed.to_owned();
    }
    format!("{root_posix}/{trimmed}")
}

fn serialize_json_value<T: Serialize>(value: &T, context: &str) -> Result<Value, AdapterError> {
    serde_json::to_value(value).map_err(|err| AdapterError::Parse {
        tool: "oxlint".to_owned(),
        message: format!("failed to serialize {context} to JSON: {err}"),
    })
}

fn toml_string_array(items: &[String]) -> String {
    let encoded: Vec<String> = items.iter().map(|item| toml_basic_string(item)).collect();
    format!("[{}]", encoded.join(", "))
}

fn toml_basic_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
#[path = "ephemeral_tests.rs"]
mod tests;
