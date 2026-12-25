use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{ConfigError, Toggle, default_true};

const BUILTIN_LANGUAGES: &[&str] = &["ts", "rust", "python", "go"];

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LanguagesConfig {
    #[serde(default)]
    pub ts: TsLanguageConfig,
    #[serde(default)]
    pub rust: RustLanguageConfig,
    #[serde(default)]
    pub python: PythonLanguageConfig,
    #[serde(default)]
    pub go: GoLanguageConfig,
    #[serde(flatten)]
    pub custom: BTreeMap<String, CustomLanguageConfig>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PythonLanguageConfig {
    #[serde(default)]
    pub enabled: Toggle,
    #[serde(default = "default_true")]
    pub fmt: bool,
    #[serde(default = "default_python_select")]
    pub select: Vec<String>,
    #[serde(default)]
    pub ignore: Vec<String>,
    #[serde(default)]
    pub line_length: Option<usize>,
}

impl Default for PythonLanguageConfig {
    fn default() -> Self {
        Self {
            enabled: Toggle::Auto,
            fmt: true,
            select: default_python_select(),
            ignore: Vec::new(),
            line_length: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoLanguageConfig {
    #[serde(default)]
    pub enabled: Toggle,
    #[serde(default = "default_true")]
    pub fmt: bool,
    #[serde(default)]
    pub allow_go_vet_fallback: bool,
}

impl Default for GoLanguageConfig {
    fn default() -> Self {
        Self {
            enabled: Toggle::Auto,
            fmt: true,
            allow_go_vet_fallback: false,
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

pub fn validate_languages_config(languages: &LanguagesConfig) -> Result<(), ConfigError> {
    for (id, lang) in &languages.custom {
        if id.trim().is_empty() || BUILTIN_LANGUAGES.contains(&id.as_str()) {
            return Err(validation_err(format!(
                "invalid custom language key `{id}`"
            )));
        }
        if lang.extensions.is_empty() && lang.manifests.is_empty() {
            return Err(validation_err(format!(
                "languages.{id} must declare at least one entry in `extensions` or `manifests`"
            )));
        }
        if let Some(tool) = &lang.tool {
            validate_custom_tool(id, tool)?;
        }
        if let Some(lint) = &lang.lint {
            validate_custom_lint(id, lint)?;
        }
        if let Some(fmt) = &lang.fmt {
            validate_custom_fmt(id, fmt)?;
        }
    }
    Ok(())
}

fn validate_custom_tool(id: &str, tool: &CustomToolConfig) -> Result<(), ConfigError> {
    if tool.bin.trim().is_empty() {
        return Err(validation_err(format!(
            "languages.{id}.tool.bin must not be empty"
        )));
    }
    match tool.provider {
        CustomToolProvider::System => Ok(()),
        CustomToolProvider::Binary => {
            if !tool
                .version
                .as_deref()
                .is_some_and(|v| !v.trim().is_empty())
            {
                return Err(validation_err(format!(
                    "languages.{id}.tool.version is required for provider \"binary\""
                )));
            }
            if !tool.url.as_deref().is_some_and(|u| !u.trim().is_empty()) {
                return Err(validation_err(format!(
                    "languages.{id}.tool.url is required for provider \"binary\""
                )));
            }
            let sha_ok = tool
                .sha256
                .as_deref()
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
            if !sha_ok {
                return Err(validation_err(format!(
                    "languages.{id}.tool.sha256 must be a 64-character hex string for provider \"binary\""
                )));
            }
            Ok(())
        }
        CustomToolProvider::Npm => {
            if tool.version.is_none() && tool.packages.is_empty() {
                return Err(validation_err(format!(
                    "languages.{id}.tool must specify `version` or `packages` for provider \"npm\""
                )));
            }
            if let Some(version) = &tool.version
                && !is_exact_semver(version)
            {
                return Err(validation_err(format!(
                    "languages.{id}.tool.version `{version}` must be an exact semver version (no ranges)"
                )));
            }
            for (pkg, version) in &tool.packages {
                if pkg.trim().is_empty() || !is_exact_semver(version) {
                    return Err(validation_err(format!(
                        "languages.{id}.tool.packages[\"{pkg}\"] = `{version}` must use a non-empty name and exact semver version"
                    )));
                }
            }
            Ok(())
        }
    }
}

fn validate_custom_lint(id: &str, lint: &CustomLintConfig) -> Result<(), ConfigError> {
    if lint.command.is_empty() {
        return Err(validation_err(format!(
            "languages.{id}.lint.command must not be empty"
        )));
    }
    if let Some(fix_cmd) = &lint.fix_command
        && fix_cmd.is_empty()
    {
        return Err(validation_err(format!(
            "languages.{id}.lint.fix_command must not be empty"
        )));
    }
    if lint.format == CustomLintFormat::Regex {
        let pattern = lint
            .regex
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                validation_err(format!(
                    "languages.{id}.lint.regex is required when format = \"regex\""
                ))
            })?;
        let compiled = regex::Regex::new(pattern).map_err(|err| {
            validation_err(format!(
                "languages.{id}.lint.regex failed to compile: {err}"
            ))
        })?;
        let has_file = compiled.capture_names().flatten().any(|n| n == "file");
        let has_message = compiled.capture_names().flatten().any(|n| n == "message");
        if !has_file || !has_message {
            return Err(validation_err(format!(
                "languages.{id}.lint.regex must define named capture groups `file` and `message`"
            )));
        }
    }
    Ok(())
}

fn validate_custom_fmt(id: &str, fmt: &CustomFmtConfig) -> Result<(), ConfigError> {
    if fmt.command.is_empty() {
        return Err(validation_err(format!(
            "languages.{id}.fmt.command must not be empty"
        )));
    }
    if let Some(check_cmd) = &fmt.check_command
        && check_cmd.is_empty()
    {
        return Err(validation_err(format!(
            "languages.{id}.fmt.check_command must not be empty"
        )));
    }
    Ok(())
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

fn validation_err(message: String) -> ConfigError {
    ConfigError::Validation { message }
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

fn default_python_select() -> Vec<String> {
    ["E", "F", "B", "W", "S", "UP", "SIM", "PT", "RUF"]
        .into_iter()
        .map(str::to_owned)
        .collect()
}
