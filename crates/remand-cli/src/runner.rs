use std::path::{Path, PathBuf};
use std::process::Command;

use remand_adapters::AdapterError;
use remand_core::config::{CONFIG_FILE_NAME, ConfigError, Mode, RemandConfig, parse_config};
use remand_core::diff::{DiffError, DiffSnapshot, FileChangeKind};
use remand_core::evidence::EvidenceError;
use remand_core::ratchet::RatchetError;
use remand_guards::GuardError;

pub const EXIT_PASS: i32 = 0;
pub const EXIT_FAIL: i32 = 1;
pub const EXIT_ESCALATE: i32 = 2;
pub const EXIT_ERROR: i32 = 3;

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("{0}")]
    Config(#[from] ConfigError),
    #[error("{0}")]
    Diff(#[from] DiffError),
    #[error("{0}")]
    Guard(#[from] GuardError),
    #[error("{0}")]
    Ratchet(#[from] RatchetError),
    #[error("{0}")]
    Evidence(#[from] EvidenceError),
    #[error("{0}")]
    Adapter(#[from] AdapterError),
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid JSON in {context}: {source}")]
    Json {
        context: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("unknown rule ID `{rule_id}`; run `remand explain <RULE_ID>` with a valid catalog ID")]
    UnknownRule { rule_id: String },
    #[error("{0}")]
    Message(String),
}

impl CliError {
    pub fn exit_code(&self) -> i32 {
        EXIT_ERROR
    }
}

pub fn resolve_mode(explicit: Option<Mode>, config_default: Mode) -> Mode {
    let env_ci = std::env::var("CI").is_ok_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
    Mode::resolve(explicit, config_default, env_ci)
}

pub fn resolve_repo_root(start: &Path) -> PathBuf {
    let output = Command::new("git")
        .current_dir(start)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(["rev-parse", "--show-toplevel"])
        .output();
    if let Ok(out) = output
        && out.status.success()
        && let Ok(raw) = String::from_utf8(out.stdout)
    {
        let trimmed = raw.trim_end_matches(['\r', '\n']);
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    start.to_path_buf()
}

pub fn load_staged_config(repo_root: &Path) -> Result<RemandConfig, CliError> {
    // WHY: Under `--staged`, read remand.toml from the git index (falling back to HEAD) so an
    // unstaged working-tree edit cannot weaken governance or guard settings for staged changes.
    for spec in [":remand.toml", "HEAD:remand.toml"] {
        let output = Command::new("git")
            .current_dir(repo_root)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .args(["-c", "core.quotepath=false", "show", spec])
            .output()
            .map_err(|source| CliError::Io {
                path: repo_root.join(CONFIG_FILE_NAME),
                source,
            })?;
        if output.status.success() {
            let raw = String::from_utf8(output.stdout)
                .map_err(|err| CliError::Message(format!("invalid UTF-8 in git {spec}: {err}")))?;
            return Ok(parse_config(&raw, Path::new(CONFIG_FILE_NAME))?);
        }
    }
    Ok(RemandConfig::default())
}

pub fn base_governance_config(
    working_config: &RemandConfig,
    mode: Mode,
    diff: &DiffSnapshot,
) -> RemandConfig {
    if mode != Mode::Agent {
        return working_config.clone();
    }

    let config_entry = diff
        .files
        .iter()
        .find(|file| {
            matches!(
                &file.kind,
                FileChangeKind::Renamed { from } if normalize_posix(from) == CONFIG_FILE_NAME
            )
        })
        .or_else(|| {
            diff.files.iter().find(|file| {
                normalize_posix(&file.path) == CONFIG_FILE_NAME
                    && !matches!(file.kind, FileChangeKind::Added | FileChangeKind::Untracked)
            })
        })
        .or_else(|| {
            diff.files
                .iter()
                .find(|file| normalize_posix(&file.path) == CONFIG_FILE_NAME)
        });

    let Some(entry) = config_entry else {
        return working_config.clone();
    };

    let base_cfg = match (&entry.kind, entry.base_content.as_deref()) {
        (FileChangeKind::Added | FileChangeKind::Untracked, _) => RemandConfig::default(),
        (_, Some(raw)) => parse_config(raw, Path::new(CONFIG_FILE_NAME)).unwrap_or_default(),
        (_, None) => RemandConfig::default(),
    };

    let mut effective = working_config.clone();
    effective.diff.lock_configs = base_cfg.diff.lock_configs;
    effective.diff.allow_ratchet_shrink_in_agent_mode =
        base_cfg.diff.allow_ratchet_shrink_in_agent_mode;
    effective
}

pub fn normalize_posix(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    let mut trimmed = replaced.as_str();
    while let Some(rest) = trimmed.strip_prefix("./") {
        trimmed = rest;
    }
    trimmed.to_owned()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use remand_core::diff::ChangedFile;

    use super::*;

    fn diff_with(file: ChangedFile) -> DiffSnapshot {
        DiffSnapshot {
            repo_root: PathBuf::from("."),
            base_ref: Some("HEAD".to_owned()),
            has_head: true,
            files: vec![file],
        }
    }

    #[test]
    fn base_governance_config_hardens_rename_delete_and_add_in_agent_mode() {
        let mut weakened = RemandConfig::default();
        weakened.diff.lock_configs = vec![];
        weakened.diff.allow_ratchet_shrink_in_agent_mode = true;

        let strict_base = "version = 1\n\n[diff]\nlock_configs = [\"remand.toml\", \"custom.toml\"]\nallow_ratchet_shrink_in_agent_mode = false\n";

        let renamed = diff_with(ChangedFile {
            path: "remand.bak".to_owned(),
            kind: FileChangeKind::Renamed {
                from: "remand.toml".to_owned(),
            },
            added_lines: BTreeSet::new(),
            removed_lines: BTreeSet::new(),
            base_content: Some(strict_base.to_owned()),
            current_content: Some(strict_base.to_owned()),
        });
        let eff_rename = base_governance_config(&weakened, Mode::Agent, &renamed);
        assert_eq!(
            eff_rename.diff.lock_configs,
            vec!["remand.toml", "custom.toml"]
        );
        assert!(!eff_rename.diff.allow_ratchet_shrink_in_agent_mode);

        let deleted = diff_with(ChangedFile {
            path: "remand.toml".to_owned(),
            kind: FileChangeKind::Deleted,
            added_lines: BTreeSet::new(),
            removed_lines: BTreeSet::new(),
            base_content: Some(strict_base.to_owned()),
            current_content: None,
        });
        let eff_delete = base_governance_config(&weakened, Mode::Agent, &deleted);
        assert_eq!(
            eff_delete.diff.lock_configs,
            vec!["remand.toml", "custom.toml"]
        );
        assert!(!eff_delete.diff.allow_ratchet_shrink_in_agent_mode);

        let added = diff_with(ChangedFile {
            path: "remand.toml".to_owned(),
            kind: FileChangeKind::Added,
            added_lines: BTreeSet::new(),
            removed_lines: BTreeSet::new(),
            base_content: None,
            current_content: Some("version = 1\n".to_owned()),
        });
        let eff_add = base_governance_config(&weakened, Mode::Agent, &added);
        assert_eq!(
            eff_add.diff.lock_configs,
            RemandConfig::default().diff.lock_configs
        );

        let rename_and_add = DiffSnapshot {
            repo_root: PathBuf::from("."),
            base_ref: Some("HEAD".to_owned()),
            has_head: true,
            files: vec![
                ChangedFile {
                    path: "remand.toml".to_owned(),
                    kind: FileChangeKind::Added,
                    added_lines: BTreeSet::new(),
                    removed_lines: BTreeSet::new(),
                    base_content: None,
                    current_content: Some("version = 1\n[diff]\nlock_configs = []\n".to_owned()),
                },
                ChangedFile {
                    path: "z_remand.bak".to_owned(),
                    kind: FileChangeKind::Renamed {
                        from: "remand.toml".to_owned(),
                    },
                    added_lines: BTreeSet::new(),
                    removed_lines: BTreeSet::new(),
                    base_content: Some(strict_base.to_owned()),
                    current_content: Some(strict_base.to_owned()),
                },
            ],
        };
        let eff_rename_and_add = base_governance_config(&weakened, Mode::Agent, &rename_and_add);
        assert_eq!(
            eff_rename_and_add.diff.lock_configs,
            vec!["remand.toml", "custom.toml"]
        );
        assert!(!eff_rename_and_add.diff.allow_ratchet_shrink_in_agent_mode);
    }
}
