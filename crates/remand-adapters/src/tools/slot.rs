use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use fs2::FileExt;
use remand_core::config::{RemandConfig, ToolsConfig};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{ToolError, ToolResolution};

pub(crate) const READY_STAMP_FILE: &str = ".ready.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ReadyStamp {
    pub id: String,
    pub provider: String,
    pub version: String,
    pub bin_rel: String,
    #[serde(default)]
    pub checksum: Option<String>,
}

pub fn resolve_cache_root(config: &ToolsConfig) -> PathBuf {
    resolve_cache_root_with_env(config, |key| std::env::var(key).ok())
}

pub(crate) fn resolve_cache_root_with_env(
    config: &ToolsConfig,
    get_env: impl Fn(&str) -> Option<String>,
) -> PathBuf {
    if let Some(env_dir) = get_env("REMAND_TOOLS_DIR")
        && !env_dir.trim().is_empty()
    {
        return PathBuf::from(env_dir.trim());
    }
    if !config.cache_dir.trim().is_empty() {
        return PathBuf::from(config.cache_dir.trim());
    }
    if cfg!(windows) {
        if let Some(local_app_data) = get_env("LOCALAPPDATA")
            && !local_app_data.trim().is_empty()
        {
            return PathBuf::from(local_app_data.trim())
                .join("remand")
                .join("tools");
        }
        if let Some(user_profile) = get_env("USERPROFILE")
            && !user_profile.trim().is_empty()
        {
            return PathBuf::from(user_profile.trim())
                .join(".remand")
                .join("tools");
        }
    }
    if let Some(home) = get_env("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home.trim()).join(".remand").join("tools");
    }
    PathBuf::from(".remand").join("tools")
}

pub(crate) fn acquire_slot_lock_with_wait_notice(
    tool_dir: &Path,
    lock_path: &Path,
    on_wait: impl FnOnce(),
) -> Result<std::fs::File, ToolError> {
    std::fs::create_dir_all(tool_dir).map_err(|source| ToolError::Io {
        path: tool_dir.to_path_buf(),
        source,
    })?;
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|source| ToolError::Io {
            path: lock_path.to_path_buf(),
            source,
        })?;
    match file.try_lock_exclusive() {
        Ok(()) => return Ok(file),
        Err(err) if is_lock_contended(&err) => {
            on_wait();
        }
        Err(source) => {
            return Err(ToolError::Io {
                path: lock_path.to_path_buf(),
                source,
            });
        }
    }
    file.lock_exclusive().map_err(|source| ToolError::Io {
        path: lock_path.to_path_buf(),
        source,
    })?;
    Ok(file)
}

fn is_lock_contended(err: &std::io::Error) -> bool {
    err.kind() == ErrorKind::WouldBlock
        || (cfg!(windows) && err.raw_os_error() == fs2::lock_contended_error().raw_os_error())
}

pub(crate) fn read_ready_resolution(
    slot_dir: &Path,
    provider: &'static str,
) -> Option<ToolResolution> {
    let raw = std::fs::read_to_string(slot_dir.join(READY_STAMP_FILE)).ok()?;
    let stamp: ReadyStamp = serde_json::from_str(&raw).ok()?;
    if stamp.provider != provider {
        return None;
    }
    let bin_path = slot_dir.join(&stamp.bin_rel);
    if !bin_path.is_file() {
        return None;
    }
    Some(ToolResolution {
        bin_path,
        root_dir: slot_dir.to_path_buf(),
        version: stamp.version,
        provider,
    })
}

pub(crate) fn commit_staging(
    staging: tempfile::TempDir,
    slot_dir: &Path,
    stamp: &ReadyStamp,
) -> Result<(), ToolError> {
    let stamp_path = staging.path().join(READY_STAMP_FILE);
    let encoded = serde_json::to_string_pretty(stamp).map_err(|err| ToolError::InstallFailed {
        tool: stamp.id.clone(),
        detail: format!("failed to serialize ready stamp: {err}"),
    })?;
    std::fs::write(&stamp_path, encoded).map_err(|source| ToolError::Io {
        path: stamp_path,
        source,
    })?;
    if slot_dir.exists() {
        std::fs::remove_dir_all(slot_dir).map_err(|source| ToolError::Io {
            path: slot_dir.to_path_buf(),
            source,
        })?;
    }
    let kept = staging.keep();
    std::fs::rename(&kept, slot_dir).map_err(|source| {
        if let Err(rm_err) = std::fs::remove_dir_all(&kept) {
            return ToolError::InstallFailed {
                tool: stamp.id.clone(),
                detail: format!("failed to commit slot ({source}) and cleanup staging ({rm_err})"),
            };
        }
        ToolError::Io {
            path: slot_dir.to_path_buf(),
            source,
        }
    })
}

pub(crate) fn clean_unreferenced_slots(
    cache_root: &Path,
    active_slots: &BTreeSet<PathBuf>,
) -> Result<usize, ToolError> {
    let mut removed = 0usize;
    for provider in ["binary", "npm"] {
        let provider_dir = cache_root.join(provider);
        if !provider_dir.is_dir() {
            continue;
        }
        let tool_dirs = std::fs::read_dir(&provider_dir).map_err(|source| ToolError::Io {
            path: provider_dir.clone(),
            source,
        })?;
        for tool_entry in tool_dirs.flatten() {
            let tool_path = tool_entry.path();
            if !tool_path.is_dir() {
                continue;
            }
            let slots = std::fs::read_dir(&tool_path).map_err(|source| ToolError::Io {
                path: tool_path.clone(),
                source,
            })?;
            for slot_entry in slots.flatten() {
                let name = slot_entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.starts_with(".staging-") {
                    continue;
                }
                let Ok(ft) = slot_entry.file_type() else {
                    continue;
                };
                let slot_path = slot_entry.path();
                if !ft.is_dir() || active_slots.contains(&slot_path) {
                    continue;
                }
                let lock_path = tool_path.join(format!("{name_str}.lock"));
                let lock_file = OpenOptions::new()
                    .create(true)
                    .read(true)
                    .write(true)
                    .truncate(false)
                    .open(&lock_path)
                    .map_err(|source| ToolError::Io {
                        path: lock_path.clone(),
                        source,
                    })?;
                match lock_file.try_lock_exclusive() {
                    Ok(()) => {}
                    Err(err)
                        if err.kind() == ErrorKind::WouldBlock
                            || (cfg!(windows)
                                && err.raw_os_error()
                                    == fs2::lock_contended_error().raw_os_error()) =>
                    {
                        continue;
                    }
                    Err(source) => {
                        return Err(ToolError::Io {
                            path: lock_path,
                            source,
                        });
                    }
                }
                if !slot_path.is_dir() {
                    continue;
                }
                std::fs::remove_dir_all(&slot_path).map_err(|source| ToolError::Io {
                    path: slot_path.clone(),
                    source,
                })?;
                removed += 1;
            }
        }
    }
    Ok(removed)
}

pub(crate) fn validate_tool_id_segment(id: &str) -> Result<(), ToolError> {
    let invalid = id.trim().is_empty()
        || id == "."
        || id == ".."
        || id.contains('/')
        || id.contains('\\')
        || id.contains('\0');
    if invalid {
        return Err(ToolError::InstallFailed {
            tool: id.to_owned(),
            detail: format!("invalid tool identifier `{id}`"),
        });
    }
    Ok(())
}

pub(crate) fn is_exact_semver(raw: &str) -> bool {
    let (without_build, build) = match raw.split_once('+') {
        Some((left, right)) => (left, Some(right)),
        None => (raw, None),
    };
    let (core, prerelease) = match without_build.split_once('-') {
        Some((left, right)) => (left, Some(right)),
        None => (without_build, None),
    };
    let mut core_parts = core.split('.');
    let (Some(major), Some(minor), Some(patch), None) = (
        core_parts.next(),
        core_parts.next(),
        core_parts.next(),
        core_parts.next(),
    ) else {
        return false;
    };
    if ![major, minor, patch]
        .into_iter()
        .all(is_canonical_numeric_ident)
    {
        return false;
    }
    if let Some(pre) = prerelease
        && !pre.split('.').all(|ident| {
            is_semver_ident(ident)
                && (!ident.bytes().all(|b| b.is_ascii_digit()) || is_canonical_numeric_ident(ident))
        })
    {
        return false;
    }
    build.is_none_or(|meta| meta.split('.').all(is_semver_ident))
}

pub(crate) fn sanitize_segment(raw: &str) -> String {
    raw.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

pub(crate) fn hash_package_map(packages: &BTreeMap<String, String>, bin_name: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bin_name.as_bytes());
    hasher.update(b"\0");
    for (pkg, version) in packages {
        hasher.update(pkg.as_bytes());
        hasher.update(b"=");
        hasher.update(version.as_bytes());
        hasher.update(b"\n");
    }
    hex_prefix(&hasher.finalize(), 16)
}

pub(crate) fn short_hash(parts: &[&[u8]]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part);
    }
    hex_prefix(&hasher.finalize(), 16)
}

pub(crate) fn env_is_truthy(key: &str) -> bool {
    std::env::var(key).is_ok_and(|val| matches!(val.trim(), "1" | "true" | "TRUE" | "yes" | "YES"))
}

pub(crate) fn collect_active_slots_for_config(
    cache_root: &Path,
    config: &RemandConfig,
) -> BTreeSet<PathBuf> {
    let mut active = BTreeSet::new();
    let mut ids = vec![
        super::ToolId::Oxc { type_aware: true },
        super::ToolId::Ruff,
        super::ToolId::GolangciLint,
    ];
    for name in config.languages.custom.keys() {
        ids.push(super::ToolId::Custom(name.clone()));
    }
    for id in ids {
        match super::registry::resolve_plan(&id, config) {
            Ok(super::registry::ToolPlan::Binary(spec)) => {
                active.insert(cache_root.join("binary").join(spec.id).join(spec.slot_key));
            }
            Ok(super::registry::ToolPlan::Npm(spec)) => {
                active.insert(cache_root.join("npm").join(spec.id).join(spec.slot_key));
            }
            Ok(super::registry::ToolPlan::System { .. }) | Err(_) => {}
        }
    }
    active
}

fn is_canonical_numeric_ident(ident: &str) -> bool {
    !ident.is_empty()
        && ident.bytes().all(|b| b.is_ascii_digit())
        && (ident.len() == 1 || !ident.starts_with('0'))
}

fn is_semver_ident(ident: &str) -> bool {
    !ident.is_empty()
        && ident
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn hex_prefix(bytes: &[u8], chars: usize) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
        .chars()
        .take(chars)
        .collect()
}
