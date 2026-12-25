use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::ToolError;
use super::archive::{
    extract_tar_gz_safe, extract_zip_safe, set_unix_mode, validate_archive_entry_path,
};
use super::registry::{ArchiveKind, BinaryToolSpec};

const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

pub trait BinaryFetcher: Send + Sync {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, ToolError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct UreqBinaryFetcher;

impl BinaryFetcher for UreqBinaryFetcher {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, ToolError> {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .build()
            .new_agent();
        let mut response = agent
            .get(url)
            .call()
            .map_err(|err| ToolError::InstallFailed {
                tool: url.to_owned(),
                detail: format!("download failed: {err}"),
            })?;
        response
            .body_mut()
            .with_config()
            .limit(MAX_DOWNLOAD_BYTES)
            .read_to_vec()
            .map_err(|err| ToolError::InstallFailed {
                tool: url.to_owned(),
                detail: format!("failed to read download body: {err}"),
            })
    }
}

pub fn verify_sha256_hex(bytes: &[u8], expected_hex: &str, tool: &str) -> Result<(), ToolError> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();

    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ToolError::ChecksumMismatch {
            tool: tool.to_owned(),
            expected,
            actual,
        });
    }

    let diff = expected
        .bytes()
        .zip(actual.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b));
    if diff != 0 {
        return Err(ToolError::ChecksumMismatch {
            tool: tool.to_owned(),
            expected,
            actual,
        });
    }
    Ok(())
}

pub fn install_binary_bundle(
    spec: &BinaryToolSpec,
    staging_dir: &Path,
    fetcher: &dyn BinaryFetcher,
) -> Result<String, ToolError> {
    let bytes = fetcher.fetch(&spec.url)?;
    verify_sha256_hex(&bytes, &spec.sha256, &spec.id)?;

    match spec.archive {
        ArchiveKind::TarGz => extract_tar_gz_safe(&bytes, staging_dir, &spec.id)?,
        ArchiveKind::Zip => extract_zip_safe(&bytes, staging_dir, &spec.id)?,
        ArchiveKind::Raw => {
            let safe_name = validate_archive_entry_path(&spec.bin_name, &spec.id)?;
            let target = staging_dir.join(&safe_name);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|source| ToolError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
            std::fs::write(&target, &bytes).map_err(|source| ToolError::Io {
                path: target.clone(),
                source,
            })?;
            set_unix_mode(&target, 0o755)?;
        }
    }

    let bin_path = find_binary_in_dir(staging_dir, &spec.bin_name).ok_or_else(|| {
        ToolError::InstallFailed {
            tool: spec.id.clone(),
            detail: format!(
                "binary `{}` not found inside extracted archive",
                spec.bin_name
            ),
        }
    })?;
    set_unix_mode(&bin_path, 0o755)?;

    let rel = bin_path
        .strip_prefix(staging_dir)
        .map_err(|_| ToolError::InstallFailed {
            tool: spec.id.clone(),
            detail: "resolved binary escaped staging directory".to_owned(),
        })?;
    Ok(rel.to_string_lossy().replace('\\', "/"))
}

pub(crate) fn find_binary_in_dir(root: &Path, bin_name: &str) -> Option<PathBuf> {
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let alt_name = if cfg!(windows) && !bin_name.ends_with(".exe") {
        Some(format!("{bin_name}.exe"))
    } else {
        None
    };

    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_file() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str == bin_name || alt_name.as_deref() == Some(name_str.as_ref()) {
                    return Some(path);
                }
            } else if ft.is_dir() && depth < 4 {
                stack.push((path, depth + 1));
            }
        }
    }
    None
}
