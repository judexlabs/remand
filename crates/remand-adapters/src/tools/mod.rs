//! Managed multi-source tool cache and provisioner.

mod archive;
mod binary;
mod npm;
mod registry;
mod slot;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use remand_core::config::{CustomToolProvider, RemandConfig};
use serde::{Deserialize, Serialize};

pub use archive::{extract_tar_gz_safe, extract_zip_safe};
pub use binary::{BinaryFetcher, UreqBinaryFetcher, verify_sha256_hex};
#[cfg(test)]
pub(crate) use npm::find_npm_bin_rel_for;
pub use npm::{MIN_NODE_VERSION, resolve_npm_client};
pub use registry::{
    DEFAULT_GOLANGCI_LINT_VERSION, DEFAULT_OXFMT_VERSION, DEFAULT_OXLINT_VERSION,
    DEFAULT_REMAND_LINT_VERSION, DEFAULT_RUFF_VERSION, DEFAULT_TSGOLINT_VERSION,
};
pub use slot::resolve_cache_root;
#[cfg(test)]
pub(crate) use slot::resolve_cache_root_with_env;

use crate::process::{CommandRunner, SystemCommandRunner};
use binary::install_binary_bundle;
use npm::install_npm_bundle;
use registry::{
    BinaryToolSpec, NpmToolSpec, current_target, resolve_builtin_binary_spec,
    resolve_custom_binary_spec, resolve_custom_npm_spec, resolve_oxc_spec,
};
use slot::{
    ReadyStamp, acquire_slot_lock, clean_unreferenced_slots, collect_active_slots_for_config,
    commit_staging, env_is_truthy, read_ready_resolution, validate_tool_id_segment,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ToolId {
    Oxc { type_aware: bool },
    Ruff,
    GolangciLint,
    Cargo,
    Gofmt,
    Custom(String),
}

impl ToolId {
    pub fn id_str(&self) -> String {
        match self {
            Self::Oxc { .. } => "oxc".to_owned(),
            Self::Ruff => "ruff".to_owned(),
            Self::GolangciLint => "golangci-lint".to_owned(),
            Self::Cargo => "cargo".to_owned(),
            Self::Gofmt => "gofmt".to_owned(),
            Self::Custom(name) => name.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResolution {
    pub bin_path: PathBuf,
    pub root_dir: PathBuf,
    pub version: String,
    pub provider: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolStatusEntry {
    pub id: String,
    pub provider: &'static str,
    pub version: String,
    pub installed: bool,
    pub path: Option<PathBuf>,
    pub detail: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("tool `{tool}` is not cached and installation is disabled/offline: {detail}")]
    OfflineOrDisabled { tool: String, detail: String },
    #[error("tool `{tool}` requires runtime `{runtime}`: {detail}")]
    MissingRuntime {
        tool: String,
        runtime: String,
        detail: String,
    },
    #[error("SHA-256 checksum mismatch for `{tool}` (expected {expected}, got {actual})")]
    ChecksumMismatch {
        tool: String,
        expected: String,
        actual: String,
    },
    #[error("unsafe archive entry `{entry}` rejected while extracting `{tool}`")]
    UnsafeArchivePath { tool: String, entry: String },
    #[error("failed to install tool `{tool}`: {detail}")]
    InstallFailed { tool: String, detail: String },
    #[error("tool cache I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub trait ToolProvisioner: Send + Sync {
    fn resolve(
        &self,
        id: &ToolId,
        config: &RemandConfig,
        offline: bool,
    ) -> Result<ToolResolution, ToolError>;

    fn sync(
        &self,
        ids: &[ToolId],
        config: &RemandConfig,
    ) -> Result<Vec<ToolStatusEntry>, ToolError>;

    fn status(&self, ids: &[ToolId], config: &RemandConfig) -> Vec<ToolStatusEntry>;

    fn clean(&self, config: &RemandConfig) -> Result<usize, ToolError>;
}

pub struct SystemToolProvisioner<R: CommandRunner = SystemCommandRunner> {
    runner: R,
    fetcher: Arc<dyn BinaryFetcher>,
}

impl Default for SystemToolProvisioner<SystemCommandRunner> {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemToolProvisioner<SystemCommandRunner> {
    pub fn new() -> Self {
        Self {
            runner: SystemCommandRunner,
            fetcher: Arc::new(UreqBinaryFetcher),
        }
    }
}

impl<R: CommandRunner> SystemToolProvisioner<R> {
    pub fn with_runner(runner: R) -> Self {
        Self {
            runner,
            fetcher: Arc::new(UreqBinaryFetcher),
        }
    }

    pub fn with_fetcher(runner: R, fetcher: Arc<dyn BinaryFetcher>) -> Self {
        Self { runner, fetcher }
    }

    fn resolve_inner(
        &self,
        id: &ToolId,
        config: &RemandConfig,
        offline: bool,
        allow_install: bool,
    ) -> Result<ToolResolution, ToolError> {
        let cache_root = resolve_cache_root(&config.tools);
        match resolve_plan(id, config)? {
            ToolPlan::System { tool_id, bin } => self.resolve_system(&tool_id, &bin),
            ToolPlan::Binary(spec) => {
                self.provision_binary(&cache_root, &spec, offline, allow_install)
            }
            ToolPlan::Npm(spec) => {
                self.provision_npm(&cache_root, &spec, config, offline, allow_install)
            }
        }
    }

    fn resolve_system(&self, tool_id: &str, bin: &str) -> Result<ToolResolution, ToolError> {
        let bin_path = PathBuf::from(bin);
        if self.runner.exists(&bin_path, Path::new(".")) {
            Ok(ToolResolution {
                bin_path,
                root_dir: PathBuf::new(),
                version: "system".to_owned(),
                provider: "system",
            })
        } else {
            Err(ToolError::MissingRuntime {
                tool: tool_id.to_owned(),
                runtime: bin.to_owned(),
                detail: format!("system tool `{bin}` was not found on PATH"),
            })
        }
    }

    fn provision_binary(
        &self,
        cache_root: &Path,
        spec: &BinaryToolSpec,
        offline: bool,
        allow_install: bool,
    ) -> Result<ToolResolution, ToolError> {
        let tool_dir = cache_root.join("binary").join(&spec.id);
        let slot_dir = tool_dir.join(&spec.slot_key);
        let lock_path = tool_dir.join(format!("{}.lock", spec.slot_key));

        let _lock = acquire_slot_lock(&tool_dir, &lock_path)?;
        if let Some(res) = read_ready_resolution(&slot_dir, "binary") {
            return Ok(res);
        }
        if offline || !allow_install {
            return Err(ToolError::OfflineOrDisabled {
                tool: spec.id.clone(),
                detail: format!(
                    "binary cache slot `{}` is absent; run `remand tools sync` online",
                    spec.slot_key
                ),
            });
        }

        let staging = tempfile::Builder::new()
            .prefix(".staging-")
            .tempdir_in(&tool_dir)
            .map_err(|source| ToolError::Io {
                path: tool_dir.clone(),
                source,
            })?;
        let bin_rel = install_binary_bundle(spec, staging.path(), self.fetcher.as_ref())?;
        let stamp = ReadyStamp {
            id: spec.id.clone(),
            provider: "binary".to_owned(),
            version: spec.version.clone(),
            bin_rel: bin_rel.clone(),
            checksum: Some(spec.sha256.clone()),
        };
        commit_staging(staging, &slot_dir, &stamp)?;
        Ok(ToolResolution {
            bin_path: slot_dir.join(bin_rel),
            root_dir: slot_dir,
            version: spec.version.clone(),
            provider: "binary",
        })
    }

    fn provision_npm(
        &self,
        cache_root: &Path,
        spec: &NpmToolSpec,
        config: &RemandConfig,
        offline: bool,
        allow_install: bool,
    ) -> Result<ToolResolution, ToolError> {
        let tool_dir = cache_root.join("npm").join(&spec.id);
        let slot_dir = tool_dir.join(&spec.slot_key);
        let lock_path = tool_dir.join(format!("{}.lock", spec.slot_key));

        let _lock = acquire_slot_lock(&tool_dir, &lock_path)?;
        if let Some(res) = read_ready_resolution(&slot_dir, "npm") {
            return Ok(res);
        }
        if offline || !allow_install {
            return Err(ToolError::OfflineOrDisabled {
                tool: spec.id.clone(),
                detail: format!(
                    "npm cache slot `{}` is absent; run `remand tools sync` online",
                    spec.slot_key
                ),
            });
        }

        let staging = tempfile::Builder::new()
            .prefix(".staging-")
            .tempdir_in(&tool_dir)
            .map_err(|source| ToolError::Io {
                path: tool_dir.clone(),
                source,
            })?;
        let bin_rel =
            install_npm_bundle(spec, config.tools.npm_client, staging.path(), &self.runner)?;
        let stamp = ReadyStamp {
            id: spec.id.clone(),
            provider: "npm".to_owned(),
            version: spec.version_label.clone(),
            bin_rel: bin_rel.clone(),
            checksum: None,
        };
        commit_staging(staging, &slot_dir, &stamp)?;
        Ok(ToolResolution {
            bin_path: slot_dir.join(bin_rel),
            root_dir: slot_dir,
            version: spec.version_label.clone(),
            provider: "npm",
        })
    }
}

impl<R: CommandRunner> ToolProvisioner for SystemToolProvisioner<R> {
    fn resolve(
        &self,
        id: &ToolId,
        config: &RemandConfig,
        offline: bool,
    ) -> Result<ToolResolution, ToolError> {
        self.resolve_inner(
            id,
            config,
            offline || env_is_truthy("REMAND_OFFLINE"),
            config.tools.auto_install,
        )
    }

    fn sync(
        &self,
        ids: &[ToolId],
        config: &RemandConfig,
    ) -> Result<Vec<ToolStatusEntry>, ToolError> {
        let env_offline = env_is_truthy("REMAND_OFFLINE");
        let mut entries = Vec::with_capacity(ids.len());
        for id in ids {
            let res = self.resolve_inner(id, config, env_offline, true)?;
            entries.push(ToolStatusEntry {
                id: id.id_str(),
                provider: res.provider,
                version: res.version,
                installed: true,
                path: Some(res.bin_path),
                detail: None,
            });
        }
        Ok(entries)
    }

    fn status(&self, ids: &[ToolId], config: &RemandConfig) -> Vec<ToolStatusEntry> {
        let cache_root = resolve_cache_root(&config.tools);
        ids.iter()
            .map(|id| match resolve_plan(id, config) {
                Err(err) => ToolStatusEntry {
                    id: id.id_str(),
                    provider: "unknown",
                    version: String::new(),
                    installed: false,
                    path: None,
                    detail: Some(err.to_string()),
                },
                Ok(ToolPlan::System { bin, .. }) => {
                    let installed = self.runner.exists(Path::new(&bin), Path::new("."));
                    ToolStatusEntry {
                        id: id.id_str(),
                        provider: "system",
                        version: "system".to_owned(),
                        installed,
                        path: installed.then(|| PathBuf::from(&bin)),
                        detail: (!installed).then(|| format!("`{bin}` not found on PATH")),
                    }
                }
                Ok(ToolPlan::Binary(spec)) => {
                    let slot_dir = cache_root
                        .join("binary")
                        .join(&spec.id)
                        .join(&spec.slot_key);
                    let res = read_ready_resolution(&slot_dir, "binary");
                    ToolStatusEntry {
                        id: spec.id,
                        provider: "binary",
                        version: spec.version,
                        installed: res.is_some(),
                        path: res.map(|r| r.bin_path),
                        detail: None,
                    }
                }
                Ok(ToolPlan::Npm(spec)) => {
                    let slot_dir = cache_root.join("npm").join(&spec.id).join(&spec.slot_key);
                    let res = read_ready_resolution(&slot_dir, "npm");
                    ToolStatusEntry {
                        id: spec.id,
                        provider: "npm",
                        version: spec.version_label,
                        installed: res.is_some(),
                        path: res.map(|r| r.bin_path),
                        detail: None,
                    }
                }
            })
            .collect()
    }

    fn clean(&self, config: &RemandConfig) -> Result<usize, ToolError> {
        let cache_root = resolve_cache_root(&config.tools);
        let active_slots = collect_active_slots_for_config(&cache_root, config);
        clean_unreferenced_slots(&cache_root, &active_slots)
    }
}

pub(crate) enum ToolPlan {
    System { tool_id: String, bin: String },
    Binary(BinaryToolSpec),
    Npm(NpmToolSpec),
}

pub(crate) fn resolve_plan(id: &ToolId, config: &RemandConfig) -> Result<ToolPlan, ToolError> {
    match id {
        ToolId::Oxc { type_aware } => Ok(ToolPlan::Npm(resolve_oxc_spec(config, *type_aware)?)),
        ToolId::Ruff => Ok(ToolPlan::Binary(resolve_builtin_binary_spec(
            "ruff",
            config,
            current_target(),
        )?)),
        ToolId::GolangciLint => Ok(ToolPlan::Binary(resolve_builtin_binary_spec(
            "golangci-lint",
            config,
            current_target(),
        )?)),
        ToolId::Cargo => Ok(ToolPlan::System {
            tool_id: "cargo".to_owned(),
            bin: "cargo".to_owned(),
        }),
        ToolId::Gofmt => Ok(ToolPlan::System {
            tool_id: "gofmt".to_owned(),
            bin: "gofmt".to_owned(),
        }),
        ToolId::Custom(name) => {
            validate_tool_id_segment(name)?;
            let lang =
                config
                    .languages
                    .custom
                    .get(name)
                    .ok_or_else(|| ToolError::InstallFailed {
                        tool: name.clone(),
                        detail: format!("custom language `{name}` is not configured"),
                    })?;
            let tool = lang.tool.as_ref().ok_or_else(|| ToolError::InstallFailed {
                tool: name.clone(),
                detail: format!("custom language `{name}` has no `[languages.{name}.tool]`"),
            })?;
            match tool.provider {
                CustomToolProvider::System => Ok(ToolPlan::System {
                    tool_id: name.clone(),
                    bin: tool.bin.clone(),
                }),
                CustomToolProvider::Binary => {
                    Ok(ToolPlan::Binary(resolve_custom_binary_spec(name, tool)?))
                }
                CustomToolProvider::Npm => Ok(ToolPlan::Npm(resolve_custom_npm_spec(name, tool)?)),
            }
        }
    }
}

#[cfg(test)]
mod tests;
