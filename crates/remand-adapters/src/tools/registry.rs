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
        super::ToolId::Cargo => Ok(ToolPlan::System {
            tool_id: "cargo".to_owned(),
            bin: "cargo".to_owned(),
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
