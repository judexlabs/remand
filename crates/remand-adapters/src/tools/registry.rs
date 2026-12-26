use std::collections::BTreeMap;

use remand_core::config::{CustomArchiveKind, CustomToolConfig, CustomToolProvider, RemandConfig};

use super::ToolError;
use super::slot::{
    hash_package_map, is_exact_semver, sanitize_segment, short_hash, validate_tool_id_segment,
};

pub const OXC_LOCK_PACKAGE_JSON: &str = include_str!("../../assets/oxc-lock/package.json");
pub const OXC_LOCK_PACKAGE_LOCK_JSON: &str =
    include_str!("../../assets/oxc-lock/package-lock.json");

pub const DEFAULT_OXLINT_VERSION: &str = "1.98.0";
pub const DEFAULT_OXFMT_VERSION: &str = "0.83.0";
pub const DEFAULT_REMAND_LINT_VERSION: &str = "0.1.2";
pub const DEFAULT_TSGOLINT_VERSION: &str = "7.1.2000";
pub const DEFAULT_RUFF_VERSION: &str = "0.17.8";
pub const DEFAULT_GOLANGCI_LINT_VERSION: &str = "2.16.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    TarGz,
    Zip,
    Raw,
}

impl From<CustomArchiveKind> for ArchiveKind {
    fn from(value: CustomArchiveKind) -> Self {
        match value {
            CustomArchiveKind::TarGz => Self::TarGz,
            CustomArchiveKind::Zip => Self::Zip,
            CustomArchiveKind::Raw => Self::Raw,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PinnedBinaryArtifact {
    pub target: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub archive: ArchiveKind,
    pub bin_name: &'static str,
}

#[derive(Debug, Clone)]
pub struct BinaryToolSpec {
    pub id: String,
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub archive: ArchiveKind,
    pub bin_name: String,
    pub slot_key: String,
}

#[derive(Debug, Clone)]
pub struct NpmToolSpec {
    pub id: String,
    pub version_label: String,
    pub slot_key: String,
    pub packages: BTreeMap<String, String>,
    pub use_embedded_lock: bool,
    pub bin_name: String,
}

const RUFF_ARTIFACTS: &[PinnedBinaryArtifact] = &[
    PinnedBinaryArtifact {
        target: "aarch64-apple-darwin",
        url: "https://github.com/astral-sh/ruff/releases/download/0.17.8/ruff-aarch64-apple-darwin.tar.gz",
        sha256: "4a03725c823daa642e533db3a50b8d76b11149626ec39b0bcc1ad4b356704f5b",
        archive: ArchiveKind::TarGz,
        bin_name: "ruff",
    },
    PinnedBinaryArtifact {
        target: "x86_64-apple-darwin",
        url: "https://github.com/astral-sh/ruff/releases/download/0.17.8/ruff-x86_64-apple-darwin.tar.gz",
        sha256: "5e195932481573e33ff329a081bf115d0f6aa551d81375810e6a23dcdedf6fb4",
        archive: ArchiveKind::TarGz,
        bin_name: "ruff",
    },
    PinnedBinaryArtifact {
        target: "x86_64-unknown-linux-gnu",
        url: "https://github.com/astral-sh/ruff/releases/download/0.17.8/ruff-x86_64-unknown-linux-gnu.tar.gz",
        sha256: "eb8f0373b712c82e328f85665d1db98ca3442c7e3a7bf6ba64bc9cbaaf94d5d5",
        archive: ArchiveKind::TarGz,
        bin_name: "ruff",
    },
    PinnedBinaryArtifact {
        target: "aarch64-unknown-linux-gnu",
        url: "https://github.com/astral-sh/ruff/releases/download/0.17.8/ruff-aarch64-unknown-linux-gnu.tar.gz",
        sha256: "331d7d3e4a1c2f2faf54336f796c5b77f31befd57fab370b9eeec02b29c46e19",
        archive: ArchiveKind::TarGz,
        bin_name: "ruff",
    },
    PinnedBinaryArtifact {
        target: "x86_64-pc-windows-msvc",
        url: "https://github.com/astral-sh/ruff/releases/download/0.17.8/ruff-x86_64-pc-windows-msvc.zip",
        sha256: "ed862f3aa59beac013c20006dc283b2b8db9ffe2eae04d2fbe36e2ada9c2bed0",
        archive: ArchiveKind::Zip,
        bin_name: "ruff.exe",
    },
];

const GOLANGCI_LINT_ARTIFACTS: &[PinnedBinaryArtifact] = &[
    PinnedBinaryArtifact {
        target: "aarch64-apple-darwin",
        url: "https://github.com/golangci/golangci-lint/releases/download/v2.16.0/golangci-lint-2.16.0-darwin-arm64.tar.gz",
        sha256: "8f3104e0d219eab74e020263cc3b7a19f5b8868bbf4778ccce2eaaa86bfe5bcf",
        archive: ArchiveKind::TarGz,
        bin_name: "golangci-lint",
    },
    PinnedBinaryArtifact {
        target: "x86_64-apple-darwin",
        url: "https://github.com/golangci/golangci-lint/releases/download/v2.16.0/golangci-lint-2.16.0-darwin-amd64.tar.gz",
        sha256: "7710ab59de86192b35ec8426689c2f872a76ee4bd9bb32d1b5250a46bcdbe073",
        archive: ArchiveKind::TarGz,
        bin_name: "golangci-lint",
    },
    PinnedBinaryArtifact {
        target: "x86_64-unknown-linux-gnu",
        url: "https://github.com/golangci/golangci-lint/releases/download/v2.16.0/golangci-lint-2.16.0-linux-amd64.tar.gz",
        sha256: "9bb2f6f4a1d527a30f4dbf185efcb6435e86578f3bef62eb0a476467ca15e758",
        archive: ArchiveKind::TarGz,
        bin_name: "golangci-lint",
    },
    PinnedBinaryArtifact {
        target: "aarch64-unknown-linux-gnu",
        url: "https://github.com/golangci/golangci-lint/releases/download/v2.16.0/golangci-lint-2.16.0-linux-arm64.tar.gz",
        sha256: "528fd13315d32c624407cbd1f8e0193cbb469c3911ff5c998fbc5a40091e1066",
        archive: ArchiveKind::TarGz,
        bin_name: "golangci-lint",
    },
    PinnedBinaryArtifact {
        target: "x86_64-pc-windows-msvc",
        url: "https://github.com/golangci/golangci-lint/releases/download/v2.16.0/golangci-lint-2.16.0-windows-amd64.zip",
        sha256: "56481aba18cd0c47d93598c85e369090375e83c0ee1da0b4e08f381d6cec8219",
        archive: ArchiveKind::Zip,
        bin_name: "golangci-lint.exe",
    },
];

pub fn current_target() -> Option<&'static str> {
    #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
    {
        Some("aarch64-apple-darwin")
    }
    #[cfg(all(target_arch = "x86_64", target_os = "macos"))]
    {
        Some("x86_64-apple-darwin")
    }
    #[cfg(all(target_arch = "x86_64", target_os = "linux", target_env = "gnu"))]
    {
        Some("x86_64-unknown-linux-gnu")
    }
    #[cfg(all(target_arch = "aarch64", target_os = "linux", target_env = "gnu"))]
    {
        Some("aarch64-unknown-linux-gnu")
    }
    #[cfg(all(target_arch = "x86_64", target_os = "windows", target_env = "msvc"))]
    {
        Some("x86_64-pc-windows-msvc")
    }
    #[cfg(not(any(
        all(target_arch = "aarch64", target_os = "macos"),
        all(target_arch = "x86_64", target_os = "macos"),
        all(target_arch = "x86_64", target_os = "linux", target_env = "gnu"),
        all(target_arch = "aarch64", target_os = "linux", target_env = "gnu"),
        all(target_arch = "x86_64", target_os = "windows", target_env = "msvc"),
    )))]
    {
        None
    }
}

pub fn resolve_oxc_spec(
    config: &RemandConfig,
    _type_aware: bool,
) -> Result<NpmToolSpec, ToolError> {
    let overrides = &config.tools.versions;
    let oxlint = overrides
        .get("oxlint")
        .map_or(DEFAULT_OXLINT_VERSION, String::as_str);
    let oxfmt = overrides
        .get("oxfmt")
        .map_or(DEFAULT_OXFMT_VERSION, String::as_str);
    let remand_lint = overrides
        .get("remand_lint")
        .map_or(DEFAULT_REMAND_LINT_VERSION, String::as_str);
    let tsgolint = overrides
        .get("oxlint_tsgolint")
        .map_or(DEFAULT_TSGOLINT_VERSION, String::as_str);

    let has_override = oxlint != DEFAULT_OXLINT_VERSION
        || oxfmt != DEFAULT_OXFMT_VERSION
        || remand_lint != DEFAULT_REMAND_LINT_VERSION
        || tsgolint != DEFAULT_TSGOLINT_VERSION;

    let packages = BTreeMap::from([
        ("@judexlabs/remand-lint".to_owned(), remand_lint.to_owned()),
        ("oxfmt".to_owned(), oxfmt.to_owned()),
        ("oxlint".to_owned(), oxlint.to_owned()),
        ("oxlint-tsgolint".to_owned(), tsgolint.to_owned()),
    ]);
    ensure_exact_versions(&packages, "oxc")?;

    let slot_key = if !has_override {
        short_hash(&[
            OXC_LOCK_PACKAGE_JSON.as_bytes(),
            b"\0",
            OXC_LOCK_PACKAGE_LOCK_JSON.as_bytes(),
        ])
    } else {
        hash_package_map(&packages, "oxlint")
    };

    Ok(NpmToolSpec {
        id: "oxc".to_owned(),
        version_label: format!(
            "oxlint@{oxlint}+oxfmt@{oxfmt}+remand-lint@{remand_lint}+tsgolint@{tsgolint}"
        ),
        slot_key,
        packages,
        use_embedded_lock: !has_override,
        bin_name: "oxlint".to_owned(),
    })
}

pub fn resolve_builtin_binary_spec(
    tool_id: &str,
    config: &RemandConfig,
    target: Option<&str>,
) -> Result<BinaryToolSpec, ToolError> {
    let (default_version, artifacts) = match tool_id {
        "ruff" => (DEFAULT_RUFF_VERSION, RUFF_ARTIFACTS),
        "golangci-lint" => (DEFAULT_GOLANGCI_LINT_VERSION, GOLANGCI_LINT_ARTIFACTS),
        other => {
            return Err(ToolError::InstallFailed {
                tool: other.to_owned(),
                detail: format!("unknown built-in binary tool `{other}`"),
            });
        }
    };
    let version_key = tool_id.replace('-', "_");
    if let Some(override_ver) = config
        .tools
        .versions
        .get(&version_key)
        .or_else(|| config.tools.versions.get(tool_id))
        && override_ver != default_version
    {
        return Err(ToolError::InstallFailed {
            tool: tool_id.to_owned(),
            detail: format!(
                "no pinned SHA-256 checksum for override version `{override_ver}` (built-in pin is `{default_version}`)"
            ),
        });
    }
    let target = target.ok_or_else(|| ToolError::InstallFailed {
        tool: tool_id.to_owned(),
        detail: "current platform has no pinned binary artifact".to_owned(),
    })?;
    let artifact = artifacts
        .iter()
        .find(|a| a.target == target)
        .ok_or_else(|| ToolError::InstallFailed {
            tool: tool_id.to_owned(),
            detail: format!("unsupported platform target `{target}`"),
        })?;
    Ok(BinaryToolSpec {
        id: tool_id.to_owned(),
        version: default_version.to_owned(),
        url: artifact.url.to_owned(),
        sha256: artifact.sha256.to_owned(),
        archive: artifact.archive,
        bin_name: artifact.bin_name.to_owned(),
        slot_key: format!(
            "{}-{}",
            sanitize_segment(default_version),
            &artifact.sha256[..12]
        ),
    })
}

pub fn resolve_custom_binary_spec(
    lang_id: &str,
    tool: &CustomToolConfig,
) -> Result<BinaryToolSpec, ToolError> {
    validate_tool_id_segment(lang_id)?;
    if tool.provider != CustomToolProvider::Binary {
        return Err(install_err(lang_id, "custom tool provider is not `binary`"));
    }
    let version = tool
        .version
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| install_err(lang_id, "missing `version` for custom binary tool"))?;
    let url = tool
        .url
        .as_deref()
        .filter(|u| !u.trim().is_empty())
        .ok_or_else(|| install_err(lang_id, "missing `url` for custom binary tool"))?;
    let sha256 = tool
        .sha256
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| {
            install_err(
                lang_id,
                "custom binary tool requires a 64-character hex `sha256`",
            )
        })?;
    let archive = tool
        .archive
        .map_or_else(|| infer_archive_kind(url), ArchiveKind::from);
    Ok(BinaryToolSpec {
        id: lang_id.to_owned(),
        version: version.to_owned(),
        url: url.to_owned(),
        sha256: sha256.clone(),
        archive,
        bin_name: tool.bin.clone(),
        slot_key: format!("{}-{}", sanitize_segment(version), &sha256[..12]),
    })
}

pub fn resolve_custom_npm_spec(
    lang_id: &str,
    tool: &CustomToolConfig,
) -> Result<NpmToolSpec, ToolError> {
    validate_tool_id_segment(lang_id)?;
    if tool.provider != CustomToolProvider::Npm {
        return Err(install_err(lang_id, "custom tool provider is not `npm`"));
    }
    let mut packages = tool.packages.clone();
    if packages.is_empty() {
        let version = tool.version.as_deref().ok_or_else(|| {
            install_err(lang_id, "custom npm tool requires `version` or `packages`")
        })?;
        packages.insert(tool.bin.clone(), version.to_owned());
    }
    ensure_exact_versions(&packages, lang_id)?;
    let slot_key = hash_package_map(&packages, &tool.bin);
    let version_label = packages
        .iter()
        .map(|(k, v)| format!("{k}@{v}"))
        .collect::<Vec<_>>()
        .join("+");
    Ok(NpmToolSpec {
        id: lang_id.to_owned(),
        version_label,
        slot_key,
        packages,
        use_embedded_lock: false,
        bin_name: tool.bin.clone(),
    })
}

fn ensure_exact_versions(packages: &BTreeMap<String, String>, tool: &str) -> Result<(), ToolError> {
    for (pkg, version) in packages {
        if pkg.trim().is_empty() || !is_exact_semver(version) {
            return Err(ToolError::InstallFailed {
                tool: tool.to_owned(),
                detail: format!("package `{pkg}` version `{version}` must be an exact semver"),
            });
        }
    }
    Ok(())
}

fn infer_archive_kind(url: &str) -> ArchiveKind {
    let path = url.split('?').next().unwrap_or(url);
    if path.ends_with(".zip") {
        ArchiveKind::Zip
    } else if path.ends_with(".tar.gz") || path.ends_with(".tgz") {
        ArchiveKind::TarGz
    } else {
        ArchiveKind::Raw
    }
}

fn install_err(tool: &str, detail: &str) -> ToolError {
    ToolError::InstallFailed {
        tool: tool.to_owned(),
        detail: detail.to_owned(),
    }
}

pub(crate) enum ToolPlan {
    System { tool_id: String, bin: String },
    Binary(BinaryToolSpec),
    Npm(NpmToolSpec),
}

pub(crate) fn resolve_plan(
    id: &super::ToolId,
    config: &RemandConfig,
) -> Result<ToolPlan, ToolError> {
    match id {
        super::ToolId::Oxc { type_aware } => {
            Ok(ToolPlan::Npm(resolve_oxc_spec(config, *type_aware)?))
        }
        super::ToolId::Ruff => Ok(ToolPlan::Binary(resolve_builtin_binary_spec(
            "ruff",
            config,
            current_target(),
        )?)),
        super::ToolId::GolangciLint => Ok(ToolPlan::Binary(resolve_builtin_binary_spec(
            "golangci-lint",
            config,
            current_target(),
        )?)),
        super::ToolId::Cargo => Ok(ToolPlan::System {
            tool_id: "cargo".to_owned(),
            bin: "cargo".to_owned(),
        }),
        super::ToolId::Gofmt => Ok(ToolPlan::System {
            tool_id: "gofmt".to_owned(),
            bin: "gofmt".to_owned(),
        }),
        super::ToolId::Custom(name) => {
            super::slot::validate_tool_id_segment(name)?;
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
