#[path = "config_languages_validate.rs"]
mod validate;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use self::validate::validate_languages_config;
use super::{ConfigError, Toggle, default_true};

const BUILTIN_LANGUAGES: &[&str] = &["ts", "rust"];

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LanguagesConfig {
    #[serde(default)]
    pub ts: TsLanguageConfig,
    #[serde(default)]
    pub rust: RustLanguageConfig,
    #[serde(flatten)]
    pub custom: BTreeMap<String, CustomLanguageConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TsSource {
    #[default]
    Auto,
    Native,
    Managed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TsPreset {
    Recommended,
    #[default]
    Strict,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TsFmtOptions {
    #[serde(default = "default_true")]
    pub single_quote: bool,
    #[serde(default = "default_true")]
    pub semi: bool,
    #[serde(default = "default_print_width")]
    pub print_width: usize,
    #[serde(default = "default_tab_width")]
    pub tab_width: usize,
    #[serde(default = "default_trailing_comma")]
    pub trailing_comma: String,
    #[serde(default = "default_true")]
    pub sort_package_json: bool,
}

impl Default for TsFmtOptions {
    fn default() -> Self {
        Self {
            single_quote: true,
            semi: true,
            print_width: default_print_width(),
            tab_width: default_tab_width(),
            trailing_comma: default_trailing_comma(),
            sort_package_json: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TsRuleOverride {
    pub files: Vec<String>,
    #[serde(default)]
    pub rules: BTreeMap<String, toml::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TsLanguageConfig {
    #[serde(default)]
    pub enabled: Toggle,
    #[serde(default)]
    pub source: TsSource,
    #[serde(default)]
    pub lint_command: Option<Vec<String>>,
    #[serde(default)]
    pub fmt_command: Option<Vec<String>>,
    #[serde(default)]
    pub preset: TsPreset,
    #[serde(default)]
    pub type_aware: Toggle,
    #[serde(default)]
    pub type_check: Toggle,
    #[serde(default = "default_true")]
    pub fmt: bool,
    #[serde(default)]
    pub fmt_web_assets: bool,
    #[serde(default)]
    pub fmt_options: TsFmtOptions,
    #[serde(default)]
    pub rules: BTreeMap<String, toml::Value>,
    #[serde(default)]
    pub overrides: Vec<TsRuleOverride>,
}

impl Default for TsLanguageConfig {
    fn default() -> Self {
        Self {
            enabled: Toggle::Auto,
            source: TsSource::Auto,
            lint_command: None,
            fmt_command: None,
            preset: TsPreset::Strict,
            type_aware: Toggle::Auto,
            type_check: Toggle::Auto,
            fmt: true,
            fmt_web_assets: false,
            fmt_options: TsFmtOptions::default(),
            rules: BTreeMap::new(),
            overrides: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RustLanguageConfig {
    #[serde(default)]
    pub enabled: Toggle,
    #[serde(default = "default_true")]
    pub fmt: bool,
}

impl Default for RustLanguageConfig {
    fn default() -> Self {
        Self {
            enabled: Toggle::Auto,
            fmt: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomLanguageConfig {
    #[serde(default)]
    pub enabled: Toggle,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub manifests: Vec<String>,
    #[serde(default)]
    pub entropy: bool,
    #[serde(default)]
    pub expand_files: bool,
    #[serde(default)]
    pub tool: Option<CustomToolConfig>,
    #[serde(default)]
    pub lint: Option<CustomLintConfig>,
    #[serde(default)]
    pub fmt: Option<CustomFmtConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomToolProvider {
    System,
    Binary,
    Npm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CustomArchiveKind {
    #[serde(rename = "tar.gz")]
    TarGz,
    #[serde(rename = "zip")]
    Zip,
    #[serde(rename = "raw")]
    Raw,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomToolConfig {
    pub provider: CustomToolProvider,
    pub bin: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub archive: Option<CustomArchiveKind>,
    #[serde(default)]
    pub packages: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomLintFormat {
    Sarif,
    Json,
    Regex,
    ExitCode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomLintConfig {
    pub command: Vec<String>,
    #[serde(default)]
    pub fix_command: Option<Vec<String>>,
    pub format: CustomLintFormat,
    #[serde(default)]
    pub regex: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub fix: Option<String>,
    #[serde(default)]
    pub do_not: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomFmtCheckFormat {
    ListFiles,
    #[default]
    ExitCode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomFmtConfig {
    pub command: Vec<String>,
    #[serde(default)]
    pub check_command: Option<Vec<String>>,
    #[serde(default)]
    pub check_format: CustomFmtCheckFormat,
}

pub(super) fn is_exact_semver(raw: &str) -> bool {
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

    if let Some(meta) = build
        && !meta.split('.').all(is_semver_ident)
    {
        return false;
    }

    true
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

fn default_print_width() -> usize {
    100
}

fn default_tab_width() -> usize {
    2
}

fn default_trailing_comma() -> String {
    "all".to_owned()
}
