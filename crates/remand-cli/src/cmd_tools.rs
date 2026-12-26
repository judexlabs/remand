use std::path::Path;
use std::sync::Arc;

use remand_adapters::tools::{
    SystemToolProvisioner, ToolProvisioner, ToolStatusEntry, resolve_cache_root,
};
use remand_adapters::{detect_stacks, required_tools_for_stacks};
use remand_core::config::load_config;
use remand_core::progress::{ProgressEvent, ProgressReporter};
use serde_json::json;

use crate::cli::{FormatArg, ToolsAction};
use crate::runner::{CliError, EXIT_FAIL, EXIT_PASS};

pub fn run_tools_with_progress(
    repo_root: &Path,
    action: ToolsAction,
    format: FormatArg,
    progress: Arc<dyn ProgressReporter>,
) -> Result<(i32, String), CliError> {
    let provisioner = SystemToolProvisioner::new().with_progress(Arc::clone(&progress));
    run_tools_inner(repo_root, action, format, &provisioner, progress.as_ref())
}

#[cfg(test)]
pub(crate) fn run_tools_with<P: ToolProvisioner>(
    repo_root: &Path,
    action: ToolsAction,
    format: FormatArg,
    provisioner: &P,
) -> Result<(i32, String), CliError> {
    run_tools_inner(
        repo_root,
        action,
        format,
        provisioner,
        &remand_core::progress::NoopProgress,
    )
}

fn run_tools_inner<P: ToolProvisioner>(
    repo_root: &Path,
    action: ToolsAction,
    format: FormatArg,
    provisioner: &P,
    progress: &dyn ProgressReporter,
) -> Result<(i32, String), CliError> {
    let tools_format = match format {
        FormatArg::Compact => ToolsFormat::Compact,
        FormatArg::Json => ToolsFormat::Json,
        FormatArg::Sarif => {
            return Err(CliError::Message(
                "unsupported format `sarif` for `remand tools`; use `compact` or `json`".to_owned(),
            ));
        }
    };

    let config = load_config(repo_root)?;
    progress.emit(ProgressEvent::TaskStart {
        id: "stacks".to_owned(),
        label: "detect language stacks".to_owned(),
    });
    let stacks = detect_stacks(repo_root, &config);
    progress.emit(ProgressEvent::TaskFinish {
        id: "stacks".to_owned(),
        summary: if stacks.len() == 1 {
            "1 stack".to_owned()
        } else {
            format!("{} stacks", stacks.len())
        },
    });
    let required = required_tools_for_stacks(&stacks, &config, repo_root);
    let cache_root = resolve_cache_root(&config.tools);
    let cache_display = cache_root.display().to_string();

    match action {
        ToolsAction::Status => {
            let entries = provisioner.status(&required, &config);
            let missing = entries.iter().filter(|entry| !entry.installed).count();
            let code = if missing == 0 { EXIT_PASS } else { EXIT_FAIL };
            let output = match tools_format {
                ToolsFormat::Compact => render_status_compact(&cache_display, &entries),
                ToolsFormat::Json => serde_json::to_string_pretty(&json!({
                    "action": "status",
                    "cache_root": cache_display,
                    "installed": entries.len().saturating_sub(missing),
                    "missing": missing,
                    "tools": entries,
                }))
                .map_err(|source| CliError::Json {
                    context: "tools status".to_owned(),
                    source,
                })?,
            };
            Ok((code, output))
        }
        ToolsAction::Sync => {
            let entries = provisioner.sync(&required, &config)?;
            let output = match tools_format {
                ToolsFormat::Compact => render_sync_compact(&cache_display, &entries),
                ToolsFormat::Json => serde_json::to_string_pretty(&json!({
                    "action": "sync",
                    "cache_root": cache_display,
                    "tools": entries,
                }))
                .map_err(|source| CliError::Json {
                    context: "tools sync".to_owned(),
                    source,
                })?,
            };
            Ok((EXIT_PASS, output))
        }
        ToolsAction::Clean => {
            let removed = provisioner.clean(&config)?;
            let output = match tools_format {
                ToolsFormat::Compact => {
                    let noun = if removed == 1 { "slot" } else { "slots" };
                    format!("Cleaned {removed} unreferenced tool {noun} from {cache_display}.")
                }
                ToolsFormat::Json => serde_json::to_string_pretty(&json!({
                    "action": "clean",
                    "cache_root": cache_display,
                    "removed": removed,
                }))
                .map_err(|source| CliError::Json {
                    context: "tools clean".to_owned(),
                    source,
                })?,
            };
            Ok((EXIT_PASS, output))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolsFormat {
    Compact,
    Json,
}

fn render_status_compact(cache_root: &str, entries: &[ToolStatusEntry]) -> String {
    if entries.is_empty() {
        return format!("Tools (cache: {cache_root}): 0 required tools for detected stacks");
    }
    let installed = entries.iter().filter(|entry| entry.installed).count();
    let mut lines = Vec::with_capacity(entries.len() + 1);
    lines.push(format!(
        "Tools (cache: {cache_root}): {installed}/{} installed",
        entries.len()
    ));
    for entry in entries {
        lines.push(format_entry_line(entry));
    }
    lines.join("\n")
}

fn render_sync_compact(cache_root: &str, entries: &[ToolStatusEntry]) -> String {
    if entries.is_empty() {
        return format!("Tools (cache: {cache_root}): 0 required tools to sync");
    }
    let noun = if entries.len() == 1 { "tool" } else { "tools" };
    let mut lines = Vec::with_capacity(entries.len() + 1);
    lines.push(format!(
        "Synced {} {noun} into {cache_root}:",
        entries.len()
    ));
    for entry in entries {
        lines.push(format_entry_line(entry));
    }
    lines.join("\n")
}

fn format_entry_line(entry: &ToolStatusEntry) -> String {
    let state = if entry.installed {
        "installed"
    } else {
        "missing"
    };
    let mut line = format!(
        "  {} [{}] {} {state}",
        entry.id, entry.provider, entry.version
    );
    if let Some(path) = &entry.path {
        line.push_str(&format!(" ({})", path.display()));
    }
    if let Some(detail) = &entry.detail {
        line.push_str(&format!(" — {detail}"));
    }
    line
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use remand_adapters::tools::{ToolError, ToolId, ToolResolution};
    use remand_core::config::RemandConfig;

    use super::*;

    struct FakeProvisioner {
        status_entries: Vec<ToolStatusEntry>,
        sync_entries: Vec<ToolStatusEntry>,
        cleaned: usize,
    }

    impl ToolProvisioner for FakeProvisioner {
        fn resolve(
            &self,
            id: &ToolId,
            _config: &RemandConfig,
            _offline: bool,
        ) -> Result<ToolResolution, ToolError> {
            Err(ToolError::OfflineOrDisabled {
                tool: id.id_str(),
                detail: "fake".to_owned(),
            })
        }

        fn sync(
            &self,
            _ids: &[ToolId],
            _config: &RemandConfig,
        ) -> Result<Vec<ToolStatusEntry>, ToolError> {
            Ok(self.sync_entries.clone())
        }

        fn status(&self, _ids: &[ToolId], _config: &RemandConfig) -> Vec<ToolStatusEntry> {
            self.status_entries.clone()
        }

        fn clean(&self, _config: &RemandConfig) -> Result<usize, ToolError> {
            Ok(self.cleaned)
        }
    }

    #[test]
    fn tools_status_sync_and_clean_render_compact_and_json() {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let cache_toml = toml::Value::String(dir.path().join("cache").display().to_string());
        if let Err(err) = std::fs::write(
            dir.path().join("remand.toml"),
            format!("version = 2\n\n[tools]\ncache_dir = {cache_toml}\n"),
        ) {
            panic!("write remand.toml failed: {err}");
        }

        let fake = FakeProvisioner {
            status_entries: vec![
                ToolStatusEntry {
                    id: "oxc".to_owned(),
                    provider: "npm",
                    version: "1.98.0".to_owned(),
                    installed: true,
                    path: Some(PathBuf::from("cache/oxlint")),
                    detail: None,
                },
                ToolStatusEntry {
                    id: "sqlfluff".to_owned(),
                    provider: "binary",
                    version: "3.3.0".to_owned(),
                    installed: false,
                    path: None,
                    detail: Some("not cached".to_owned()),
                },
            ],
            sync_entries: vec![ToolStatusEntry {
                id: "sqlfluff".to_owned(),
                provider: "binary",
                version: "3.3.0".to_owned(),
                installed: true,
                path: Some(PathBuf::from("cache/sqlfluff")),
                detail: None,
            }],
            cleaned: 2,
        };

        let (st_code, st_compact) =
            match run_tools_with(dir.path(), ToolsAction::Status, FormatArg::Compact, &fake) {
                Ok(res) => res,
                Err(err) => panic!("status compact failed: {err}"),
            };
        assert_eq!(st_code, EXIT_FAIL);
        assert!(st_compact.contains("1/2 installed"));
        assert!(st_compact.contains("oxc [npm] 1.98.0 installed"));
        assert!(st_compact.contains("sqlfluff [binary] 3.3.0 missing — not cached"));

        let (st_json_code, st_json_raw) =
            match run_tools_with(dir.path(), ToolsAction::Status, FormatArg::Json, &fake) {
                Ok(res) => res,
                Err(err) => panic!("status json failed: {err}"),
            };
        assert_eq!(st_json_code, EXIT_FAIL);
        let st_json: serde_json::Value = match serde_json::from_str(&st_json_raw) {
            Ok(v) => v,
            Err(err) => panic!("invalid status json: {err}"),
        };
        assert_eq!(st_json["action"], "status");
        assert_eq!(st_json["installed"], 1);
        assert_eq!(st_json["missing"], 1);
        assert_eq!(st_json["tools"].as_array().map(Vec::len), Some(2));

        let (sync_code, sync_compact) =
            match run_tools_with(dir.path(), ToolsAction::Sync, FormatArg::Compact, &fake) {
                Ok(res) => res,
                Err(err) => panic!("sync compact failed: {err}"),
            };
        assert_eq!(sync_code, EXIT_PASS);
        assert!(sync_compact.contains("Synced 1 tool"));
        assert!(sync_compact.contains("sqlfluff [binary] 3.3.0 installed"));

        let (sync_json_code, sync_json_raw) =
            match run_tools_with(dir.path(), ToolsAction::Sync, FormatArg::Json, &fake) {
                Ok(res) => res,
                Err(err) => panic!("sync json failed: {err}"),
            };
        assert_eq!(sync_json_code, EXIT_PASS);
        let sync_json: serde_json::Value = match serde_json::from_str(&sync_json_raw) {
            Ok(v) => v,
            Err(err) => panic!("invalid sync json: {err}"),
        };
        assert_eq!(sync_json["action"], "sync");
        assert_eq!(sync_json["tools"].as_array().map(Vec::len), Some(1));

        let (clean_code, clean_compact) =
            match run_tools_with(dir.path(), ToolsAction::Clean, FormatArg::Compact, &fake) {
                Ok(res) => res,
                Err(err) => panic!("clean compact failed: {err}"),
            };
        assert_eq!(clean_code, EXIT_PASS);
        assert!(clean_compact.contains("Cleaned 2 unreferenced tool slots"));

        let (clean_json_code, clean_json_raw) =
            match run_tools_with(dir.path(), ToolsAction::Clean, FormatArg::Json, &fake) {
                Ok(res) => res,
                Err(err) => panic!("clean json failed: {err}"),
            };
        assert_eq!(clean_json_code, EXIT_PASS);
        let clean_json: serde_json::Value = match serde_json::from_str(&clean_json_raw) {
            Ok(v) => v,
            Err(err) => panic!("invalid clean json: {err}"),
        };
        assert_eq!(clean_json["action"], "clean");
        assert_eq!(clean_json["removed"], 2);

        let sarif_err =
            match run_tools_with(dir.path(), ToolsAction::Status, FormatArg::Sarif, &fake) {
                Ok(_) => panic!("expected sarif error"),
                Err(err) => err,
            };
        assert_eq!(sarif_err.exit_code(), 3);
    }

    #[test]
    fn tools_status_returns_zero_when_all_installed() {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let fake = FakeProvisioner {
            status_entries: vec![ToolStatusEntry {
                id: "cargo".to_owned(),
                provider: "system",
                version: "system".to_owned(),
                installed: true,
                path: Some(PathBuf::from("cargo")),
                detail: None,
            }],
            sync_entries: Vec::new(),
            cleaned: 0,
        };
        let (code, output) =
            match run_tools_with(dir.path(), ToolsAction::Status, FormatArg::Compact, &fake) {
                Ok(res) => res,
                Err(err) => panic!("status failed: {err}"),
            };
        assert_eq!(code, EXIT_PASS);
        assert!(output.contains("1/1 installed"));
    }
}
