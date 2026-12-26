#[path = "ratchet_scan.rs"]
mod scan;
#[cfg(test)]
#[path = "ratchet_tests.rs"]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use self::scan::{normalize_path, scan_entropy_counts};
use crate::config::RemandConfig;
use crate::diagnostic::Diagnostic;
use crate::progress::{NoopProgress, ProgressReporter};

const TABLE_MAX_FILE_LINES: &str = "max_file_lines";
const TABLE_MAX_FILES_PER_DIR: &str = "max_files_per_dir";
const TABLE_LEGACY_WAIVERS: &str = "legacy_waivers";
const TABLE_RUST_UNWRAP: &str = "rust_unwrap";
const TABLE_TS_ANY: &str = "ts_any";

const ALL_TABLES: &[&str] = &[
    TABLE_MAX_FILE_LINES,
    TABLE_MAX_FILES_PER_DIR,
    TABLE_LEGACY_WAIVERS,
    TABLE_RUST_UNWRAP,
    TABLE_TS_ANY,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatchetMetric {
    pub table: String,
    pub key: String,
    pub current: usize,
    pub baseline: Option<usize>,
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatchetReport {
    pub metrics: Vec<RatchetMetric>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, thiserror::Error)]
pub enum RatchetError {
    #[error("invalid ignore glob `{pattern}`: {source}")]
    InvalidGlob {
        pattern: String,
        #[source]
        source: globset::Error,
    },
    #[error("failed to walk workspace {path}: {source}")]
    Walk {
        path: PathBuf,
        #[source]
        source: ignore::Error,
    },
    #[error("failed to read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse remand.toml: {source}")]
    TomlParse {
        #[source]
        source: toml::de::Error,
    },
    #[error("failed to serialize remand.toml: {source}")]
    TomlSerialize {
        #[source]
        source: toml::ser::Error,
    },
    #[error("unknown ratchet table `{table}`")]
    UnknownTable { table: String },
    #[error("expected TOML table of non-negative integers for `[ratchet.{table}]`")]
    InvalidRatchetSection { table: String },
}

pub fn evaluate_entropy_and_ratchets(
    repo_root: &Path,
    config: &RemandConfig,
    extra_counts: &BTreeMap<String, BTreeMap<String, usize>>,
) -> Result<RatchetReport, RatchetError> {
    evaluate_entropy_and_ratchets_with_progress(repo_root, config, extra_counts, &NoopProgress)
}

pub fn evaluate_entropy_and_ratchets_with_progress(
    repo_root: &Path,
    config: &RemandConfig,
    extra_counts: &BTreeMap<String, BTreeMap<String, usize>>,
    progress: &dyn ProgressReporter,
) -> Result<RatchetReport, RatchetError> {
    for table in extra_counts.keys() {
        if !ALL_TABLES.contains(&table.as_str()) {
            return Err(RatchetError::UnknownTable {
                table: table.clone(),
            });
        }
    }

    let extra_extensions = entropy_extra_extensions(config);
    let mut observed =
        scan_entropy_counts(repo_root, &config.ignore.paths, &extra_extensions, progress)?;
    for (table, entries) in extra_counts {
        let target = observed.entry(table.clone()).or_default();
        for (key, value) in entries {
            target.insert(normalize_path(key), *value);
        }
    }

    let mut metrics = Vec::new();
    let mut diagnostics = Vec::new();
    for &table in ALL_TABLES {
        // WHY: Skip unobserved tables so missing telemetry is never coerced to 0, flagged as RMD-RAT-002, or deleted on sync.
        let Some(counts) = observed.get(table) else {
            continue;
        };
        let Some(baselines) = baseline_map(config, table) else {
            continue;
        };
        let limit = default_limit(config, table);

        let mut keys: BTreeSet<&str> = BTreeSet::new();
        keys.extend(counts.keys().map(String::as_str));
        keys.extend(baselines.keys().map(String::as_str));

        for key in keys {
            let current = counts.get(key).copied().unwrap_or(0);
            let baseline = baselines.get(key).copied();
            if let Some(diag) = evaluate_metric(table, key, current, baseline, limit) {
                diagnostics.push(diag);
            }
            metrics.push(RatchetMetric {
                table: table.to_owned(),
                key: key.to_owned(),
                current,
                baseline,
                limit,
            });
        }
    }

    Ok(RatchetReport {
        metrics,
        diagnostics,
    })
}

pub fn sync_ratchet_downward(
    toml_text: &str,
    report: &RatchetReport,
) -> Result<(String, usize), RatchetError> {
    let mut root: toml::Value =
        toml::from_str(toml_text).map_err(|source| RatchetError::TomlParse { source })?;
    let Some(root_table) = root.as_table_mut() else {
        return Err(RatchetError::InvalidRatchetSection {
            table: "root".to_owned(),
        });
    };
    let Some(ratchet_val) = root_table.get_mut("ratchet") else {
        return Ok((toml_text.to_owned(), 0));
    };
    let Some(ratchet_table) = ratchet_val.as_table_mut() else {
        return Err(RatchetError::InvalidRatchetSection {
            table: "ratchet".to_owned(),
        });
    };

    let by_key: BTreeMap<(&str, &str), &RatchetMetric> = report
        .metrics
        .iter()
        .map(|m| ((m.table.as_str(), m.key.as_str()), m))
        .collect();

    let mut lowered_count = 0usize;
    let mut empty_tables = Vec::new();
    for (table_name, section_val) in ratchet_table.iter_mut() {
        if !ALL_TABLES.contains(&table_name.as_str()) {
            return Err(RatchetError::UnknownTable {
                table: table_name.clone(),
            });
        }
        let Some(entries) = section_val.as_table_mut() else {
            return Err(RatchetError::InvalidRatchetSection {
                table: table_name.clone(),
            });
        };

        let mut to_remove = Vec::new();
        for (key, val) in entries.iter_mut() {
            let existing = val
                .as_integer()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| RatchetError::InvalidRatchetSection {
                    table: table_name.clone(),
                })?;
            let Some(metric) = by_key.get(&(table_name.as_str(), key.as_str())) else {
                continue;
            };
            if metric.current < existing {
                lowered_count += 1;
                if metric.current <= metric.limit {
                    to_remove.push(key.clone());
                } else {
                    let next = i64::try_from(metric.current).unwrap_or(i64::MAX);
                    *val = toml::Value::Integer(next);
                }
            }
        }
        for key in to_remove {
            entries.remove(&key);
        }
        if entries.is_empty() {
            empty_tables.push(table_name.clone());
        }
    }

    for table_name in empty_tables {
        ratchet_table.remove(&table_name);
    }
    if ratchet_table.is_empty() {
        root_table.remove("ratchet");
    }

    if lowered_count == 0 {
        return Ok((toml_text.to_owned(), 0));
    }
    let rendered =
        toml::to_string_pretty(&root).map_err(|source| RatchetError::TomlSerialize { source })?;
    Ok((rendered, lowered_count))
}

pub fn snapshot_ratchet_baselines(
    toml_text: &str,
    report: &RatchetReport,
) -> Result<String, RatchetError> {
    let mut root: toml::Value =
        toml::from_str(toml_text).map_err(|source| RatchetError::TomlParse { source })?;
    let Some(root_table) = root.as_table_mut() else {
        return Err(RatchetError::InvalidRatchetSection {
            table: "root".to_owned(),
        });
    };

    let mut changed = false;
    let mut ratchet_table = match root_table.remove("ratchet") {
        Some(toml::Value::Table(map)) => map,
        Some(_) => {
            return Err(RatchetError::InvalidRatchetSection {
                table: "ratchet".to_owned(),
            });
        }
        None => toml::map::Map::new(),
    };

    for (table_name, section_val) in &ratchet_table {
        if !ALL_TABLES.contains(&table_name.as_str()) {
            return Err(RatchetError::UnknownTable {
                table: table_name.clone(),
            });
        }
        if !section_val.is_table() {
            return Err(RatchetError::InvalidRatchetSection {
                table: table_name.clone(),
            });
        }
    }

    for metric in &report.metrics {
        if !ALL_TABLES.contains(&metric.table.as_str()) {
            return Err(RatchetError::UnknownTable {
                table: metric.table.clone(),
            });
        }
        if metric.current > metric.limit {
            let next_val = toml::Value::Integer(i64::try_from(metric.current).unwrap_or(i64::MAX));
            let section = ratchet_table
                .entry(metric.table.clone())
                .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
            if let Some(entries) = section.as_table_mut()
                && entries.get(&metric.key) != Some(&next_val)
            {
                entries.insert(metric.key.clone(), next_val);
                changed = true;
            }
        } else if let Some(entries) = ratchet_table
            .get_mut(&metric.table)
            .and_then(toml::Value::as_table_mut)
            && entries.remove(&metric.key).is_some()
        {
            changed = true;
        }
    }

    let empty_tables: Vec<String> = ratchet_table
        .iter()
        .filter_map(|(k, v)| v.as_table().filter(|t| t.is_empty()).map(|_| k.clone()))
        .collect();
    for table_name in empty_tables {
        ratchet_table.remove(&table_name);
    }
    if !ratchet_table.is_empty() {
        root_table.insert("ratchet".to_owned(), toml::Value::Table(ratchet_table));
    }

    if !changed {
        return Ok(toml_text.to_owned());
    }
    toml::to_string_pretty(&root).map_err(|source| RatchetError::TomlSerialize { source })
}

fn evaluate_metric(
    table: &str,
    key: &str,
    current: usize,
    baseline: Option<usize>,
    limit: usize,
) -> Option<Diagnostic> {
    if let Some(base) = baseline {
        if current > base {
            return Diagnostic::from_catalog(
                "RMD-RAT-001",
                key,
                1,
                1,
                format!(
                    "{table} for `{key}` grew from baseline {base} to {current} (limit {limit})"
                ),
            );
        }
        if current < base {
            let summary = if current <= limit {
                format!(
                    "{table} for `{key}` improved from baseline {base} to {current} (within limit {limit}); remove ratchet entry"
                )
            } else {
                format!(
                    "{table} for `{key}` improved from baseline {base} to {current} (limit {limit}); lower ratchet baseline to {current}"
                )
            };
            return Diagnostic::from_catalog("RMD-RAT-002", key, 1, 1, summary);
        }
        return None;
    }

    if current <= limit {
        return None;
    }
    let (rule_id, summary) = match table {
        TABLE_MAX_FILE_LINES => (
            "RMD-ENT-001",
            format!("source file has {current} lines, exceeding max_file_lines ({limit})"),
        ),
        TABLE_MAX_FILES_PER_DIR => (
            "RMD-ENT-002",
            format!(
                "directory has {current} direct source files, exceeding max_files_per_dir ({limit})"
            ),
        ),
        _ => (
            "RMD-RAT-001",
            format!("{table} for `{key}` is {current}, exceeding limit {limit}"),
        ),
    };
    Diagnostic::from_catalog(rule_id, key, 1, 1, summary)
}

pub fn entropy_extra_extensions(config: &RemandConfig) -> Vec<String> {
    let mut set = BTreeSet::new();
    for lang in config.languages.custom.values() {
        if !lang.entropy {
            continue;
        }
        for ext in &lang.extensions {
            let normalized = ext.trim().trim_start_matches('.').to_ascii_lowercase();
            if !normalized.is_empty() {
                set.insert(normalized);
            }
        }
    }
    set.into_iter().collect()
}

fn default_limit(config: &RemandConfig, table: &str) -> usize {
    match table {
        TABLE_MAX_FILE_LINES => config.guards.max_file_lines,
        TABLE_MAX_FILES_PER_DIR => config.guards.max_files_per_dir,
        _ => 0,
    }
}

fn baseline_map<'a>(config: &'a RemandConfig, table: &str) -> Option<&'a BTreeMap<String, usize>> {
    match table {
        TABLE_MAX_FILE_LINES => Some(&config.ratchet.max_file_lines),
        TABLE_MAX_FILES_PER_DIR => Some(&config.ratchet.max_files_per_dir),
        TABLE_LEGACY_WAIVERS => Some(&config.ratchet.legacy_waivers),
        TABLE_RUST_UNWRAP => Some(&config.ratchet.rust_unwrap),
        TABLE_TS_ANY => Some(&config.ratchet.ts_any),
        _ => None,
    }
}
