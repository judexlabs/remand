use globset::{Glob, GlobSet, GlobSetBuilder};

use crate::config::{CONFIG_FILE_NAME, Mode, RemandConfig};
use crate::diagnostic::Diagnostic;
use crate::diff::{ChangedFile, DiffSnapshot, FileChangeKind};

const CONFIG_LOCK_RULE_ID: &str = "RMD-CFG-001";

struct LockMatcher {
    full_path: GlobSet,
    basename: GlobSet,
}

impl LockMatcher {
    fn compile(patterns: &[String]) -> Result<Self, globset::Error> {
        let mut full_builder = GlobSetBuilder::new();
        let mut base_builder = GlobSetBuilder::new();
        for raw in patterns {
            let norm = normalize_path(raw);
            let glob = Glob::new(&norm)?;
            if norm.contains('/') {
                full_builder.add(glob);
            } else {
                full_builder.add(glob.clone());
                base_builder.add(glob);
            }
        }
        Ok(Self {
            full_path: full_builder.build()?,
            basename: base_builder.build()?,
        })
    }

    fn is_match(&self, path: &str) -> bool {
        let norm = normalize_path(path);
        let base = norm.rsplit('/').next().unwrap_or(&norm);
        self.full_path.is_match(&norm) || self.basename.is_match(base)
    }
}

pub fn check_config_lock(
    config: &RemandConfig,
    mode: Mode,
    diff: &DiffSnapshot,
) -> Vec<Diagnostic> {
    if mode != Mode::Agent {
        return Vec::new();
    }

    let matcher = match LockMatcher::compile(&config.diff.lock_configs) {
        Ok(m) => m,
        Err(err) => {
            return cfg_diag(
                CONFIG_FILE_NAME,
                format!("invalid diff.lock_configs glob pattern: {err}"),
            )
            .into_iter()
            .collect();
        }
    };

    let mut diagnostics = Vec::new();
    for file in &diff.files {
        let norm_path = normalize_path(&file.path);
        let renamed_from_locked = match &file.kind {
            FileChangeKind::Renamed { from } if matcher.is_match(from) => Some(from.as_str()),
            _ => None,
        };
        let path_locked = matcher.is_match(&norm_path);
        if !path_locked && renamed_from_locked.is_none() {
            continue;
        }

        if let Some(from) = renamed_from_locked {
            if let Some(diag) = cfg_diag(
                &norm_path,
                format!(
                    "locked configuration file `{from}` renamed to `{norm_path}` in agent mode"
                ),
            ) {
                diagnostics.push(diag);
            }
            continue;
        }

        if norm_path == CONFIG_FILE_NAME
            && file.kind == FileChangeKind::Modified
            && config.diff.allow_ratchet_shrink_in_agent_mode
        {
            match verify_ratchet_shrink_only(file) {
                Ok(()) => continue,
                Err(reason) => {
                    if let Some(diag) = cfg_diag(
                        &norm_path,
                        format!("disallowed edit to `{CONFIG_FILE_NAME}` in agent mode: {reason}"),
                    ) {
                        diagnostics.push(diag);
                    }
                    continue;
                }
            }
        }

        let summary = if norm_path == CONFIG_FILE_NAME {
            format!("locked configuration file `{norm_path}` modified in agent mode")
        } else {
            format!("locked configuration file `{norm_path}` changed in agent mode")
        };
        if let Some(diag) = cfg_diag(&norm_path, summary) {
            diagnostics.push(diag);
        }
    }

    diagnostics
}

fn verify_ratchet_shrink_only(file: &ChangedFile) -> Result<(), String> {
    let base_raw = file
        .base_content
        .as_deref()
        .ok_or_else(|| "missing base content".to_owned())?;
    let curr_raw = file
        .current_content
        .as_deref()
        .ok_or_else(|| "missing current content".to_owned())?;

    let base_val: toml::Value =
        toml::from_str(base_raw).map_err(|err| format!("invalid base TOML: {err}"))?;
    let curr_val: toml::Value =
        toml::from_str(curr_raw).map_err(|err| format!("invalid current TOML: {err}"))?;

    let base_root = base_val
        .as_table()
        .ok_or_else(|| "base remand.toml root must be a table".to_owned())?;
    let curr_root = curr_val
        .as_table()
        .ok_or_else(|| "current remand.toml root must be a table".to_owned())?;

    for (key, base_v) in base_root {
        if key == "ratchet" {
            continue;
        }
        match curr_root.get(key) {
            Some(curr_v) if curr_v == base_v => {}
            Some(_) => return Err(format!("modified `{key}` outside `[ratchet]`")),
            None => return Err(format!("removed `{key}` outside `[ratchet]`")),
        }
    }
    for key in curr_root.keys() {
        if key != "ratchet" && !base_root.contains_key(key) {
            return Err(format!("added `{key}` outside `[ratchet]`"));
        }
    }

    match (base_root.get("ratchet"), curr_root.get("ratchet")) {
        (None, None) => Ok(()),
        (None, Some(_)) => Err("added `[ratchet]` table".to_owned()),
        (Some(base_r), None) => verify_deleted_ratchet_table(base_r),
        (Some(base_r), Some(curr_r)) => verify_ratchet_section_diff(base_r, curr_r),
    }
}

fn verify_deleted_ratchet_table(base_ratchet_val: &toml::Value) -> Result<(), String> {
    let base_ratchet = base_ratchet_val
        .as_table()
        .ok_or_else(|| "base `[ratchet]` must be a table".to_owned())?;
    for (table_name, sub_val) in base_ratchet {
        verify_deleted_ratchet_subtable(table_name, sub_val)?;
    }
    Ok(())
}

fn verify_deleted_ratchet_subtable(table_name: &str, sub_val: &toml::Value) -> Result<(), String> {
    let sub = sub_val
        .as_table()
        .ok_or_else(|| format!("base `[ratchet.{table_name}]` must be a table"))?;
    for (key, val) in sub {
        let Some(num) = val.as_integer() else {
            return Err(format!(
                "removed non-numeric key `[ratchet.{table_name}].{key}`"
            ));
        };
        if num < 0 {
            return Err(format!(
                "removed negative key `[ratchet.{table_name}].{key}`"
            ));
        }
    }
    Ok(())
}

fn verify_ratchet_section_diff(
    base_ratchet_val: &toml::Value,
    curr_ratchet_val: &toml::Value,
) -> Result<(), String> {
    let base_ratchet = base_ratchet_val
        .as_table()
        .ok_or_else(|| "base `[ratchet]` must be a table".to_owned())?;
    let curr_ratchet = curr_ratchet_val
        .as_table()
        .ok_or_else(|| "current `[ratchet]` must be a table".to_owned())?;

    for (table_name, curr_sub_val) in curr_ratchet {
        let base_sub_val = base_ratchet
            .get(table_name)
            .ok_or_else(|| format!("added new ratchet table `[ratchet.{table_name}]`"))?;
        let base_sub = base_sub_val
            .as_table()
            .ok_or_else(|| format!("base `[ratchet.{table_name}]` must be a table"))?;
        let curr_sub = curr_sub_val
            .as_table()
            .ok_or_else(|| format!("current `[ratchet.{table_name}]` must be a table"))?;

        for (key, curr_entry) in curr_sub {
            let base_entry = base_sub
                .get(key)
                .ok_or_else(|| format!("added new ratchet key `[ratchet.{table_name}].{key}`"))?;
            match (base_entry, curr_entry) {
                (toml::Value::Integer(b), toml::Value::Integer(c)) => {
                    if *b < 0 || *c < 0 {
                        return Err(format!("negative value for `[ratchet.{table_name}].{key}`"));
                    }
                    if *c > *b {
                        return Err(format!(
                            "increased `[ratchet.{table_name}].{key}` from {b} to {c}"
                        ));
                    }
                }
                _ => {
                    return Err(format!("changed type of `[ratchet.{table_name}].{key}`"));
                }
            }
        }

        for (key, base_entry) in base_sub {
            if curr_sub.contains_key(key) {
                continue;
            }
            let Some(num) = base_entry.as_integer() else {
                return Err(format!(
                    "removed non-numeric key `[ratchet.{table_name}].{key}`"
                ));
            };
            if num < 0 {
                return Err(format!(
                    "removed negative key `[ratchet.{table_name}].{key}`"
                ));
            }
        }
    }

    for (table_name, base_sub_val) in base_ratchet {
        if !curr_ratchet.contains_key(table_name) {
            verify_deleted_ratchet_subtable(table_name, base_sub_val)?;
        }
    }

    Ok(())
}

fn cfg_diag(file: &str, summary: String) -> Option<Diagnostic> {
    Diagnostic::from_catalog(CONFIG_LOCK_RULE_ID, file, 1, 1, summary)
}

fn normalize_path(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    replaced.strip_prefix("./").unwrap_or(&replaced).to_owned()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use super::*;
    use crate::catalog::AgentAction;
    use crate::diff::ChangedFile;

    fn snapshot_with(files: Vec<ChangedFile>) -> DiffSnapshot {
        DiffSnapshot {
            repo_root: PathBuf::from("."),
            base_ref: Some("HEAD".to_owned()),
            has_head: true,
            files,
        }
    }

    fn modified(path: &str, base: Option<&str>, current: Option<&str>) -> ChangedFile {
        ChangedFile {
            path: path.to_owned(),
            kind: FileChangeKind::Modified,
            added_lines: BTreeSet::new(),
            removed_lines: BTreeSet::new(),
            base_content: base.map(str::to_owned),
            current_content: current.map(str::to_owned),
        }
    }

    #[test]
    fn config_lock_blocks_tsconfig_and_cargo_in_agent_mode_but_allows_in_human_and_ci() {
        let config = RemandConfig::default();
        let diff = snapshot_with(vec![
            modified("apps/web/tsconfig.json", Some("a"), Some("b")),
            modified("Cargo.toml", Some("a"), Some("b")),
            ChangedFile {
                path: ".github/workflows/ci.yml.bak".to_owned(),
                kind: FileChangeKind::Renamed {
                    from: ".github/workflows/ci.yml".to_owned(),
                },
                added_lines: BTreeSet::new(),
                removed_lines: BTreeSet::new(),
                base_content: Some("a".to_owned()),
                current_content: Some("a".to_owned()),
            },
            modified("src/lib.rs", Some("a"), Some("b")),
        ]);

        let agent_diags = check_config_lock(&config, Mode::Agent, &diff);
        assert_eq!(agent_diags.len(), 3, "expected 3 locked config diagnostics");
        for diag in &agent_diags {
            assert_eq!(diag.rule_id, "RMD-CFG-001");
            assert_eq!(diag.action, AgentAction::EscalateToHuman);
        }

        assert!(check_config_lock(&config, Mode::Human, &diff).is_empty());
        assert!(check_config_lock(&config, Mode::Ci, &diff).is_empty());
    }

    #[test]
    fn config_lock_allows_strictly_decreasing_ratchet_in_remand_toml_in_agent_mode() {
        let config = RemandConfig::default();
        let base = r#"
version = 2

[gate]
fail_on_missing_tool = true

[ratchet.max_file_lines]
"src/a.ts" = 600
"src/b.ts" = 540
"#;
        let lowered_and_deleted = r#"
version = 2

[gate]
fail_on_missing_tool = true

[ratchet.max_file_lines]
"src/a.ts" = 550
"#;
        let diff = snapshot_with(vec![modified(
            CONFIG_FILE_NAME,
            Some(base),
            Some(lowered_and_deleted),
        )]);
        assert!(check_config_lock(&config, Mode::Agent, &diff).is_empty());

        let deleted_all_ratchets = r#"
version = 2

[gate]
fail_on_missing_tool = true
"#;
        let diff_deleted_table = snapshot_with(vec![modified(
            CONFIG_FILE_NAME,
            Some(base),
            Some(deleted_all_ratchets),
        )]);
        assert!(check_config_lock(&config, Mode::Agent, &diff_deleted_table).is_empty());

        let mut no_carve_out = config;
        no_carve_out.diff.allow_ratchet_shrink_in_agent_mode = false;
        let diags = check_config_lock(&no_carve_out, Mode::Agent, &diff);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].rule_id, "RMD-CFG-001");
    }

    #[test]
    fn config_lock_blocks_sneaky_remand_toml_tampering_alongside_ratchet_shrink() {
        let config = RemandConfig::default();
        let base = r#"
version = 2

[gate]
fail_on_missing_tool = true

[diff]
lock_configs = ["remand.toml", "Cargo.toml"]

[ratchet.max_file_lines]
"src/a.ts" = 600
"src/b.ts" = 540
"#;
        let cases = [
            (
                "flips fail_on_missing_tool",
                "version = 2\n[gate]\nfail_on_missing_tool = false\n[diff]\nlock_configs = [\"remand.toml\", \"Cargo.toml\"]\n[ratchet.max_file_lines]\n\"src/a.ts\" = 550\n\"src/b.ts\" = 540\n",
            ),
            (
                "raises sibling ratchet",
                "version = 2\n[gate]\nfail_on_missing_tool = true\n[diff]\nlock_configs = [\"remand.toml\", \"Cargo.toml\"]\n[ratchet.max_file_lines]\n\"src/a.ts\" = 550\n\"src/b.ts\" = 541\n",
            ),
            (
                "edits lock_configs",
                "version = 2\n[gate]\nfail_on_missing_tool = true\n[diff]\nlock_configs = [\"Cargo.toml\"]\n[ratchet.max_file_lines]\n\"src/a.ts\" = 550\n\"src/b.ts\" = 540\n",
            ),
            (
                "adds new ratchet key",
                "version = 2\n[gate]\nfail_on_missing_tool = true\n[diff]\nlock_configs = [\"remand.toml\", \"Cargo.toml\"]\n[ratchet.max_file_lines]\n\"src/a.ts\" = 550\n\"src/b.ts\" = 540\n\"src/new.ts\" = 520\n",
            ),
            (
                "adds new ratchet table",
                "version = 2\n[gate]\nfail_on_missing_tool = true\n[diff]\nlock_configs = [\"remand.toml\", \"Cargo.toml\"]\n[ratchet.max_file_lines]\n\"src/a.ts\" = 550\n\"src/b.ts\" = 540\n[ratchet.ts_any]\n\"src/a.ts\" = 1\n",
            ),
            (
                "changes ratchet value type",
                "version = 2\n[gate]\nfail_on_missing_tool = true\n[diff]\nlock_configs = [\"remand.toml\", \"Cargo.toml\"]\n[ratchet.max_file_lines]\n\"src/a.ts\" = 550.0\n\"src/b.ts\" = 540\n",
            ),
            ("malformed current toml", "version = [unclosed"),
        ];

        for (label, current) in cases {
            let diff = snapshot_with(vec![modified(CONFIG_FILE_NAME, Some(base), Some(current))]);
            let diags = check_config_lock(&config, Mode::Agent, &diff);
            assert_eq!(diags.len(), 1, "case `{label}` must emit RMD-CFG-001");
            assert_eq!(diags[0].rule_id, "RMD-CFG-001", "case `{label}`");
            assert_eq!(
                diags[0].action,
                AgentAction::EscalateToHuman,
                "case `{label}`"
            );
        }

        let missing_base = snapshot_with(vec![modified(CONFIG_FILE_NAME, None, Some(base))]);
        assert_eq!(
            check_config_lock(&config, Mode::Agent, &missing_base)
                .first()
                .map(|d| d.rule_id.as_str()),
            Some("RMD-CFG-001")
        );

        let missing_curr = snapshot_with(vec![modified(CONFIG_FILE_NAME, Some(base), None)]);
        assert_eq!(
            check_config_lock(&config, Mode::Agent, &missing_curr)
                .first()
                .map(|d| d.rule_id.as_str()),
            Some("RMD-CFG-001")
        );
    }
}
