use std::io::{Cursor, ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;
use tar::EntryType;
use zip::ZipArchive;

use super::ToolError;

const MAX_EXTRACTED_BYTES: u64 = 512 * 1024 * 1024;

pub fn extract_tar_gz_safe(bytes: &[u8], dest: &Path, tool: &str) -> Result<(), ToolError> {
    let dest_canon = ensure_dest_canon(dest)?;
    let gz = GzDecoder::new(Cursor::new(bytes));
    let mut archive = tar::Archive::new(gz);
    let mut total_written = 0u64;

    let entries = archive.entries().map_err(|err| ToolError::InstallFailed {
        tool: tool.to_owned(),
        detail: format!("failed to read tar.gz entries: {err}"),
    })?;

    for entry_res in entries {
        let mut entry = entry_res.map_err(|err| ToolError::InstallFailed {
            tool: tool.to_owned(),
            detail: format!("corrupt tar.gz entry: {err}"),
        })?;
        let raw_bytes = entry.path_bytes().into_owned();
        let raw_str = String::from_utf8_lossy(&raw_bytes).into_owned();
        if raw_str == "." || raw_str == "./" {
            continue;
        }
        let rel = validate_archive_entry_path(&raw_str, tool)?;
        let entry_type = entry.header().entry_type();
        let mode = entry.header().mode().unwrap_or(0o644) & 0o777;

        match entry_type {
            EntryType::Directory => {
                let out_path = ensure_dir_no_symlink(&dest_canon, &rel, tool, &raw_str)?;
                ensure_inside_dest(&out_path, &dest_canon, tool, &raw_str)?;
            }
            EntryType::Regular | EntryType::GNUSparse => {
                let out_path = prepare_entry_path(&dest_canon, &rel, tool, &raw_str)?;
                let written = copy_bounded(
                    &mut entry,
                    &out_path,
                    MAX_EXTRACTED_BYTES,
                    total_written,
                    tool,
                )?;
                total_written = total_written.saturating_add(written);
                set_unix_mode(&out_path, mode)?;
            }
            EntryType::Symlink | EntryType::Link => {
                let link_raw = entry
                    .link_name()
                    .map_err(|err| ToolError::InstallFailed {
                        tool: tool.to_owned(),
                        detail: format!("failed to read link target for `{raw_str}`: {err}"),
                    })?
                    .ok_or_else(|| ToolError::UnsafeArchivePath {
                        tool: tool.to_owned(),
                        entry: raw_str.clone(),
                    })?;
                let link_str = link_raw.to_string_lossy().into_owned();
                if entry_type == EntryType::Symlink {
                    let _ = validate_link_target(&dest_canon, &rel, &link_str, false, tool)?;
                    let out_path = prepare_entry_path(&dest_canon, &rel, tool, &raw_str)?;
                    create_symlink(&link_str, &out_path, tool)?;
                } else {
                    let out_path = prepare_entry_path(&dest_canon, &rel, tool, &raw_str)?;
                    let clean_target = validate_archive_entry_path(&link_str, tool)?;
                    let target_rel = validate_link_target(
                        &dest_canon,
                        &rel,
                        &clean_target.to_string_lossy(),
                        true,
                        tool,
                    )?;
                    let existing =
                        verify_existing_no_symlink(&dest_canon, &target_rel, tool, &link_str)?;
                    ensure_inside_dest(&existing, &dest_canon, tool, &link_str)?;
                    std::fs::hard_link(&existing, &out_path).map_err(|source| ToolError::Io {
                        path: out_path.clone(),
                        source,
                    })?;
                }
            }
            _ => {
                return Err(ToolError::UnsafeArchivePath {
                    tool: tool.to_owned(),
                    entry: raw_str,
                });
            }
        }
    }
    Ok(())
}

pub fn extract_zip_safe(bytes: &[u8], dest: &Path, tool: &str) -> Result<(), ToolError> {
    let dest_canon = ensure_dest_canon(dest)?;
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).map_err(|err| ToolError::InstallFailed {
            tool: tool.to_owned(),
            detail: format!("failed to open zip archive: {err}"),
        })?;
    let mut total_written = 0u64;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|err| ToolError::InstallFailed {
                tool: tool.to_owned(),
                detail: format!("corrupt zip entry at index {idx}: {err}"),
            })?;
        let raw_name = entry.name().to_owned();
        if raw_name == "." || raw_name == "./" {
            continue;
        }
        let rel = validate_archive_entry_path(&raw_name, tool)?;
        if entry.enclosed_name().is_none() {
            return Err(ToolError::UnsafeArchivePath {
                tool: tool.to_owned(),
                entry: raw_name,
            });
        }
        let unix_mode = entry.unix_mode();

        if entry.is_dir() {
            let out_path = ensure_dir_no_symlink(&dest_canon, &rel, tool, &raw_name)?;
            ensure_inside_dest(&out_path, &dest_canon, tool, &raw_name)?;
            continue;
        }

        if let Some(mode) = unix_mode
            && (mode & 0o170000) == 0o120000
        {
            let mut target = String::new();
            entry
                .by_ref()
                .take(4096)
                .read_to_string(&mut target)
                .map_err(|err| ToolError::InstallFailed {
                    tool: tool.to_owned(),
                    detail: format!("failed to read zip symlink `{raw_name}`: {err}"),
                })?;
            let _ = validate_link_target(&dest_canon, &rel, &target, false, tool)?;
            let out_path = prepare_entry_path(&dest_canon, &rel, tool, &raw_name)?;
            create_symlink(&target, &out_path, tool)?;
            continue;
        }

        let out_path = prepare_entry_path(&dest_canon, &rel, tool, &raw_name)?;
        let written = copy_bounded(
            &mut entry,
            &out_path,
            MAX_EXTRACTED_BYTES,
            total_written,
            tool,
        )?;
        total_written = total_written.saturating_add(written);
        if let Some(mode) = unix_mode {
            set_unix_mode(&out_path, mode & 0o777)?;
        }
    }
    Ok(())
}

pub(crate) fn validate_archive_entry_path(raw: &str, tool: &str) -> Result<PathBuf, ToolError> {
    if raw.is_empty()
        || raw.contains('\0')
        || raw.starts_with('/')
        || raw.starts_with('\\')
        || has_windows_drive_prefix(raw)
        || raw.split(['/', '\\']).any(|seg| seg == "..")
    {
        return Err(ToolError::UnsafeArchivePath {
            tool: tool.to_owned(),
            entry: raw.to_owned(),
        });
    }

    let mut clean = PathBuf::new();
    for comp in Path::new(raw).components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ToolError::UnsafeArchivePath {
                    tool: tool.to_owned(),
                    entry: raw.to_owned(),
                });
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(ToolError::UnsafeArchivePath {
            tool: tool.to_owned(),
            entry: raw.to_owned(),
        });
    }
    Ok(clean)
}

#[cfg(unix)]
pub(crate) fn set_unix_mode(path: &Path, mode: u32) -> Result<(), ToolError> {
    use std::os::unix::fs::PermissionsExt;
    let perms = std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(path, perms).map_err(|source| ToolError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(not(unix))]
pub(crate) fn set_unix_mode(_path: &Path, _mode: u32) -> Result<(), ToolError> {
    Ok(())
}

fn ensure_dest_canon(dest: &Path) -> Result<PathBuf, ToolError> {
    std::fs::create_dir_all(dest).map_err(|source| ToolError::Io {
        path: dest.to_path_buf(),
        source,
    })?;
    std::fs::canonicalize(dest).map_err(|source| ToolError::Io {
        path: dest.to_path_buf(),
        source,
    })
}

/// Walks parent components with `symlink_metadata` before creating missing directories,
/// and rejects if any parent or the destination leaf is already a symlink.
fn prepare_entry_path(
    dest_canon: &Path,
    rel: &Path,
    tool: &str,
    raw_entry: &str,
) -> Result<PathBuf, ToolError> {
    let parent_dir = match rel.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            ensure_dir_no_symlink(dest_canon, parent, tool, raw_entry)?
        }
        _ => dest_canon.to_path_buf(),
    };
    let file_name = rel
        .file_name()
        .ok_or_else(|| ToolError::UnsafeArchivePath {
            tool: tool.to_owned(),
            entry: raw_entry.to_owned(),
        })?;
    let out_path = parent_dir.join(file_name);
    reject_existing_symlink(&out_path, tool, raw_entry)?;
    Ok(out_path)
}

fn ensure_dir_no_symlink(
    dest_canon: &Path,
    rel_dir: &Path,
    tool: &str,
    raw_entry: &str,
) -> Result<PathBuf, ToolError> {
    let mut cur = dest_canon.to_path_buf();
    for comp in rel_dir.components() {
        let Component::Normal(seg) = comp else {
            return Err(ToolError::UnsafeArchivePath {
                tool: tool.to_owned(),
                entry: raw_entry.to_owned(),
            });
        };
        cur.push(seg);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                return Err(ToolError::UnsafeArchivePath {
                    tool: tool.to_owned(),
                    entry: raw_entry.to_owned(),
                });
            }
            Ok(_) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => {
                std::fs::create_dir(&cur).map_err(|source| ToolError::Io {
                    path: cur.clone(),
                    source,
                })?;
            }
            Err(source) => {
                return Err(ToolError::Io { path: cur, source });
            }
        }
    }
    ensure_inside_dest(&cur, dest_canon, tool, raw_entry)?;
    Ok(cur)
}

fn verify_existing_no_symlink(
    dest_canon: &Path,
    rel: &Path,
    tool: &str,
    raw_entry: &str,
) -> Result<PathBuf, ToolError> {
    let mut cur = dest_canon.to_path_buf();
    for comp in rel.components() {
        let Component::Normal(seg) = comp else {
            return Err(ToolError::UnsafeArchivePath {
                tool: tool.to_owned(),
                entry: raw_entry.to_owned(),
            });
        };
        cur.push(seg);
        let meta = std::fs::symlink_metadata(&cur).map_err(|source| ToolError::Io {
            path: cur.clone(),
            source,
        })?;
        if meta.file_type().is_symlink() {
            return Err(ToolError::UnsafeArchivePath {
                tool: tool.to_owned(),
                entry: raw_entry.to_owned(),
            });
        }
    }
    Ok(cur)
}

fn validate_link_target(
    dest_canon: &Path,
    entry_rel: &Path,
    target: &str,
    relative_to_root: bool,
    tool: &str,
) -> Result<PathBuf, ToolError> {
    if target.is_empty()
        || target.contains('\0')
        || target.starts_with('/')
        || target.starts_with('\\')
        || has_windows_drive_prefix(target)
    {
        return Err(ToolError::UnsafeArchivePath {
            tool: tool.to_owned(),
            entry: target.to_owned(),
        });
    }

    let mut resolved = PathBuf::new();
    if !relative_to_root && let Some(parent) = entry_rel.parent() {
        for comp in parent.components() {
            if let Component::Normal(seg) = comp {
                resolved.push(seg);
            }
        }
    }
    // WHY: Disallow `..` after any normal segment so a symlink cannot step into a
    // not-yet-created path (e.g. `c/d/..`) that a later entry replaces with a symlink (`c/d -> ..`).
    let mut saw_normal = false;
    for seg in target.split(['/', '\\']) {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if saw_normal || !resolved.pop() {
                return Err(ToolError::UnsafeArchivePath {
                    tool: tool.to_owned(),
                    entry: target.to_owned(),
                });
            }
        } else {
            saw_normal = true;
            resolved.push(seg);
        }
        let candidate = dest_canon.join(&resolved);
        if std::fs::symlink_metadata(&candidate).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(ToolError::UnsafeArchivePath {
                tool: tool.to_owned(),
                entry: target.to_owned(),
            });
        }
    }
    Ok(resolved)
}

fn has_windows_drive_prefix(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn reject_existing_symlink(path: &Path, tool: &str, raw_entry: &str) -> Result<(), ToolError> {
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(ToolError::UnsafeArchivePath {
            tool: tool.to_owned(),
            entry: raw_entry.to_owned(),
        });
    }
    Ok(())
}

fn ensure_inside_dest(
    path: &Path,
    dest_canon: &Path,
    tool: &str,
    raw_entry: &str,
) -> Result<(), ToolError> {
    let canon = std::fs::canonicalize(path).map_err(|source| ToolError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    if !canon.starts_with(dest_canon) {
        return Err(ToolError::UnsafeArchivePath {
            tool: tool.to_owned(),
            entry: raw_entry.to_owned(),
        });
    }
    Ok(())
}

fn copy_bounded(
    reader: &mut dyn Read,
    out_path: &Path,
    max_total: u64,
    already_written: u64,
    tool: &str,
) -> Result<u64, ToolError> {
    let remaining = max_total.saturating_sub(already_written);
    let mut limited = reader.take(remaining.saturating_add(1));
    let mut file = std::fs::File::create(out_path).map_err(|source| ToolError::Io {
        path: out_path.to_path_buf(),
        source,
    })?;
    let mut buf = [0u8; 16 * 1024];
    let mut written = 0u64;
    loop {
        let n = limited
            .read(&mut buf)
            .map_err(|err| ToolError::InstallFailed {
                tool: tool.to_owned(),
                detail: format!("failed to extract `{}`: {err}", out_path.display()),
            })?;
        if n == 0 {
            break;
        }
        written = written.saturating_add(n as u64);
        if written > remaining {
            return Err(ToolError::InstallFailed {
                tool: tool.to_owned(),
                detail: "extracted archive exceeded safety size limit".to_owned(),
            });
        }
        file.write_all(&buf[..n]).map_err(|source| ToolError::Io {
            path: out_path.to_path_buf(),
            source,
        })?;
    }
    Ok(written)
}

#[cfg(unix)]
fn create_symlink(target: &str, link_path: &Path, _tool: &str) -> Result<(), ToolError> {
    std::os::unix::fs::symlink(target, link_path).map_err(|source| ToolError::Io {
        path: link_path.to_path_buf(),
        source,
    })
}

#[cfg(not(unix))]
fn create_symlink(_target: &str, _link_path: &Path, tool: &str) -> Result<(), ToolError> {
    Err(ToolError::InstallFailed {
        tool: tool.to_owned(),
        detail: "symlinks inside archives are not supported on this platform".to_owned(),
    })
}
