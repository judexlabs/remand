use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use remand_core::progress::{ProgressEvent, ProgressReporter, format_bytes};
use ring::rand::SecureRandom as _;
use rustls::SignatureScheme;
use rustls::crypto::{
    CryptoProvider, GetRandomFailed, KeyProvider, SecureRandom, WebPkiSupportedAlgorithms,
};
use rustls::pki_types::PrivateKeyDer;
use rustls::sign::SigningKey;
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use webpki::ring as webpki_ring;

use super::ToolError;
use super::archive::{
    extract_tar_gz_safe, extract_zip_safe, set_unix_mode, validate_archive_entry_path,
};
use super::registry::{ArchiveKind, BinaryToolSpec};

const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;
const DOWNLOAD_CHUNK_BYTES: usize = 32 * 1024;
const PROGRESS_BYTE_STEP: u64 = 256 * 1024;
const PROGRESS_TIME_STEP: Duration = Duration::from_millis(100);

#[derive(Debug)]
struct RingBackend;

impl SecureRandom for RingBackend {
    fn fill(&self, buf: &mut [u8]) -> Result<(), GetRandomFailed> {
        ring::rand::SystemRandom::new()
            .fill(buf)
            .map_err(|_| GetRandomFailed)
    }
}

impl KeyProvider for RingBackend {
    fn load_private_key(
        &self,
        key_der: PrivateKeyDer<'static>,
    ) -> Result<Arc<dyn SigningKey>, rustls::Error> {
        rustls::crypto::ring::sign::any_supported_type(&key_der)
    }
}

const RING_SIG_ALGS: WebPkiSupportedAlgorithms = WebPkiSupportedAlgorithms {
    all: &[
        webpki_ring::ECDSA_P256_SHA256,
        webpki_ring::ECDSA_P256_SHA384,
        webpki_ring::ECDSA_P384_SHA256,
        webpki_ring::ECDSA_P384_SHA384,
        webpki_ring::ED25519,
        webpki_ring::RSA_PSS_2048_8192_SHA256_LEGACY_KEY,
        webpki_ring::RSA_PSS_2048_8192_SHA384_LEGACY_KEY,
        webpki_ring::RSA_PSS_2048_8192_SHA512_LEGACY_KEY,
        webpki_ring::RSA_PKCS1_2048_8192_SHA256,
        webpki_ring::RSA_PKCS1_2048_8192_SHA384,
        webpki_ring::RSA_PKCS1_2048_8192_SHA512,
        webpki_ring::RSA_PKCS1_2048_8192_SHA256_ABSENT_PARAMS,
        webpki_ring::RSA_PKCS1_2048_8192_SHA384_ABSENT_PARAMS,
        webpki_ring::RSA_PKCS1_2048_8192_SHA512_ABSENT_PARAMS,
    ],
    mapping: &[
        (
            SignatureScheme::ECDSA_NISTP384_SHA384,
            &[
                webpki_ring::ECDSA_P384_SHA384,
                webpki_ring::ECDSA_P256_SHA384,
            ],
        ),
        (
            SignatureScheme::ECDSA_NISTP256_SHA256,
            &[
                webpki_ring::ECDSA_P256_SHA256,
                webpki_ring::ECDSA_P384_SHA256,
            ],
        ),
        (SignatureScheme::ED25519, &[webpki_ring::ED25519]),
        (
            SignatureScheme::RSA_PSS_SHA512,
            &[webpki_ring::RSA_PSS_2048_8192_SHA512_LEGACY_KEY],
        ),
        (
            SignatureScheme::RSA_PSS_SHA384,
            &[webpki_ring::RSA_PSS_2048_8192_SHA384_LEGACY_KEY],
        ),
        (
            SignatureScheme::RSA_PSS_SHA256,
            &[webpki_ring::RSA_PSS_2048_8192_SHA256_LEGACY_KEY],
        ),
        (
            SignatureScheme::RSA_PKCS1_SHA512,
            &[webpki_ring::RSA_PKCS1_2048_8192_SHA512],
        ),
        (
            SignatureScheme::RSA_PKCS1_SHA384,
            &[webpki_ring::RSA_PKCS1_2048_8192_SHA384],
        ),
        (
            SignatureScheme::RSA_PKCS1_SHA256,
            &[webpki_ring::RSA_PKCS1_2048_8192_SHA256],
        ),
    ],
};

// WHY: assemble the ring-backed CryptoProvider from non-deprecated public items
// so ureq uses ring without pulling aws-lc-sys/cmake or tripping rustls 0.23.48+
// deprecation warnings on ring::default_provider().
fn ring_crypto_provider() -> CryptoProvider {
    CryptoProvider {
        cipher_suites: rustls::crypto::ring::DEFAULT_CIPHER_SUITES.to_vec(),
        kx_groups: rustls::crypto::ring::DEFAULT_KX_GROUPS.to_vec(),
        signature_verification_algorithms: RING_SIG_ALGS,
        secure_random: &RingBackend,
        key_provider: &RingBackend,
    }
}

pub trait BinaryFetcher: Send + Sync {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, ToolError>;

    fn fetch_with_progress(
        &self,
        url: &str,
        on_progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Vec<u8>, ToolError> {
        let _ = on_progress;
        self.fetch(url)
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct UreqBinaryFetcher;

impl UreqBinaryFetcher {
    pub(crate) fn build_agent(&self) -> ureq::Agent {
        let crypto_provider = Arc::new(ring_crypto_provider());
        let tls_config = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(RootCerts::WebPki)
            .unversioned_rustls_crypto_provider(crypto_provider)
            .build();
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .tls_config(tls_config)
            .build()
            .new_agent()
    }
}

impl BinaryFetcher for UreqBinaryFetcher {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, ToolError> {
        let agent = self.build_agent();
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

    fn fetch_with_progress(
        &self,
        url: &str,
        on_progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Vec<u8>, ToolError> {
        let agent = self.build_agent();
        let mut response = agent
            .get(url)
            .call()
            .map_err(|err| ToolError::InstallFailed {
                tool: url.to_owned(),
                detail: format!("download failed: {err}"),
            })?;
        let total = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());
        if let Some(len) = total
            && len > MAX_DOWNLOAD_BYTES
        {
            return Err(ToolError::InstallFailed {
                tool: url.to_owned(),
                detail: format!(
                    "download exceeds maximum allowed size ({MAX_DOWNLOAD_BYTES} bytes)"
                ),
            });
        }

        let mut reader = response.body_mut().as_reader();
        let mut out = total
            .and_then(|n| usize::try_from(n).ok())
            .map_or_else(Vec::new, |cap| Vec::with_capacity(cap.min(8 * 1024 * 1024)));
        let mut chunk = [0u8; DOWNLOAD_CHUNK_BYTES];
        let mut downloaded = 0u64;
        let mut last_bytes = 0u64;
        let mut last_report = Instant::now();
        on_progress(0, total);

        loop {
            let n = match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => n,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => {
                    return Err(ToolError::InstallFailed {
                        tool: url.to_owned(),
                        detail: format!("failed to read download body: {err}"),
                    });
                }
            };
            downloaded = downloaded.saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
            if downloaded > MAX_DOWNLOAD_BYTES {
                return Err(ToolError::InstallFailed {
                    tool: url.to_owned(),
                    detail: format!(
                        "download exceeds maximum allowed size ({MAX_DOWNLOAD_BYTES} bytes)"
                    ),
                });
            }
            out.extend_from_slice(&chunk[..n]);
            if downloaded.saturating_sub(last_bytes) >= PROGRESS_BYTE_STEP
                || last_report.elapsed() >= PROGRESS_TIME_STEP
            {
                last_bytes = downloaded;
                last_report = Instant::now();
                on_progress(downloaded, total);
            }
        }
        on_progress(downloaded, total);
        Ok(out)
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

pub fn install_binary_bundle_with_progress(
    spec: &BinaryToolSpec,
    staging_dir: &Path,
    fetcher: &dyn BinaryFetcher,
    progress: &dyn ProgressReporter,
) -> Result<String, ToolError> {
    let task_id = format!("tool:{}", spec.id);
    progress.emit(ProgressEvent::TaskUpdate {
        id: task_id.clone(),
        detail: "downloading...".to_owned(),
    });
    let bytes = fetcher.fetch_with_progress(&spec.url, &mut |done, total| {
        let detail = match total {
            Some(len) if len > 0 => {
                format!("downloading {} / {}", format_bytes(done), format_bytes(len))
            }
            _ => format!("downloading {}", format_bytes(done)),
        };
        progress.emit(ProgressEvent::TaskUpdate {
            id: task_id.clone(),
            detail,
        });
    })?;
    progress.emit(ProgressEvent::TaskUpdate {
        id: task_id.clone(),
        detail: "verifying SHA-256".to_owned(),
    });
    verify_sha256_hex(&bytes, &spec.sha256, &spec.id)?;

    progress.emit(ProgressEvent::TaskUpdate {
        id: task_id,
        detail: "extracting archive".to_owned(),
    });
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
