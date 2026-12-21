use std::collections::BTreeMap;
use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize, Serializer};

pub const CONFIG_FILE_NAME: &str = "remand.toml";
pub const CONFIG_VERSION: u32 = 1;

const VALID_TS_RUNNERS: &[&str] = &["auto", "vp", "oxlint", "eslint"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Agent,
    #[default]
    Human,
    Ci,
}

impl Mode {
    pub fn resolve(explicit: Option<Mode>, config_default: Mode, ci_env: bool) -> Mode {
        if let Some(mode) = explicit {
            return mode;
        }
        if ci_env {
            return Mode::Ci;
        }
        config_default
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Human => "human",
            Self::Ci => "ci",
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormat {
    #[default]
    Compact,
    Json,
    Sarif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentScope {
    Off,
    #[default]
    Diff,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Toggle {
    #[default]
    Auto,
    Enabled,
    Disabled,
}

impl Serialize for Toggle {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Auto => serializer.serialize_str("auto"),
            Self::Enabled => serializer.serialize_bool(true),
            Self::Disabled => serializer.serialize_bool(false),
        }
    }
}

impl<'de> Deserialize<'de> for Toggle {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ToggleVisitor;

        impl Visitor<'_> for ToggleVisitor {
            type Value = Toggle;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("\"auto\", true, or false")
            }

            fn visit_bool<E: de::Error>(self, value: bool) -> Result<Self::Value, E> {
                Ok(if value {
                    Toggle::Enabled
                } else {
                    Toggle::Disabled
                })
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                match value {
                    "auto" => Ok(Toggle::Auto),
                    other => Err(E::invalid_value(de::Unexpected::Str(other), &self)),
                }
            }
        }

        deserializer.deserialize_any(ToggleVisitor)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemandConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub gate: GateConfig,
    #[serde(default)]
    pub ignore: IgnoreConfig,
    #[serde(default)]
    pub diff: DiffConfig,
    #[serde(default)]
    pub evidence: EvidenceConfig,
    #[serde(default)]
    pub guards: GuardsConfig,
    #[serde(default)]
    pub adapters: AdaptersConfig,
    #[serde(default)]
    pub ratchet: RatchetConfig,
}

impl Default for RemandConfig {
    fn default() -> Self {
        Self {
            version: default_version(),
            gate: GateConfig::default(),
            ignore: IgnoreConfig::default(),
            diff: DiffConfig::default(),
            evidence: EvidenceConfig::default(),
            guards: GuardsConfig::default(),
            adapters: AdaptersConfig::default(),
            ratchet: RatchetConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateConfig {
    #[serde(default)]
    pub default_mode: Mode,
    #[serde(default = "default_max_issues")]
    pub max_issues: usize,
    #[serde(default = "default_true")]
    pub fail_on_missing_tool: bool,
}

impl Default for GateConfig {
    fn default() -> Self {
        Self {
            default_mode: Mode::Human,
            max_issues: default_max_issues(),
            fail_on_missing_tool: default_true(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IgnoreConfig {
    #[serde(default = "default_ignore_paths")]
    pub paths: Vec<String>,
}

impl Default for IgnoreConfig {
    fn default() -> Self {
        Self {
            paths: default_ignore_paths(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiffConfig {
    #[serde(default = "default_diff_base")]
    pub base: String,
    #[serde(default = "default_lock_configs")]
    pub lock_configs: Vec<String>,
    #[serde(default = "default_true")]
    pub allow_ratchet_shrink_in_agent_mode: bool,
}

impl Default for DiffConfig {
    fn default() -> Self {
        Self {
            base: default_diff_base(),
            lock_configs: default_lock_configs(),
            allow_ratchet_shrink_in_agent_mode: default_true(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceConfig {
    #[serde(default)]
    pub require_receipt: bool,
    #[serde(default = "default_receipt_path")]
    pub receipt_path: String,
    #[serde(default)]
    pub max_skipped_tests: usize,
}

impl Default for EvidenceConfig {
    fn default() -> Self {
        Self {
            require_receipt: false,
            receipt_path: default_receipt_path(),
            max_skipped_tests: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardsConfig {
    #[serde(default)]
    pub contract_comments: CommentScope,
    #[serde(default = "default_allowed_comment_prefixes")]
    pub allowed_comment_prefixes: Vec<String>,
    #[serde(default = "default_max_file_lines")]
    pub max_file_lines: usize,
    #[serde(default = "default_max_files_per_dir")]
    pub max_files_per_dir: usize,
}

impl Default for GuardsConfig {
    fn default() -> Self {
        Self {
            contract_comments: CommentScope::Diff,
            allowed_comment_prefixes: default_allowed_comment_prefixes(),
            max_file_lines: default_max_file_lines(),
            max_files_per_dir: default_max_files_per_dir(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdaptersConfig {
    #[serde(default)]
    pub ts: TsAdapterConfig,
    #[serde(default)]
    pub rust: AdapterToggleConfig,
    #[serde(default)]
    pub python: AdapterToggleConfig,
    #[serde(default)]
    pub go: GoAdapterConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterToggleConfig {
    #[serde(default)]
    pub enabled: Toggle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TsAdapterConfig {
    #[serde(default)]
    pub enabled: Toggle,
    #[serde(default = "default_ts_runner")]
    pub runner: String,
}

impl Default for TsAdapterConfig {
    fn default() -> Self {
        Self {
            enabled: Toggle::Auto,
            runner: default_ts_runner(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoAdapterConfig {
    #[serde(default)]
    pub enabled: Toggle,
    #[serde(default)]
    pub allow_go_vet_fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RatchetConfig {
    #[serde(default)]
    pub max_file_lines: BTreeMap<String, usize>,
    #[serde(default)]
    pub max_files_per_dir: BTreeMap<String, usize>,
    #[serde(default)]
    pub legacy_waivers: BTreeMap<String, usize>,
    #[serde(default)]
    pub rust_unwrap: BTreeMap<String, usize>,
    #[serde(default)]
    pub ts_any: BTreeMap<String, usize>,
    #[serde(default)]
    pub skipped_tests: BTreeMap<String, usize>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("failed to read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("unsupported remand.toml version {found}; expected {CONFIG_VERSION}")]
    UnsupportedVersion { found: u32 },
    #[error(
        "invalid adapters.ts.runner `{found}`; expected \"auto\", \"vp\", \"oxlint\", or \"eslint\""
    )]
    InvalidTsRunner { found: String },
}

pub fn load_config(repo_root: &Path) -> Result<RemandConfig, ConfigError> {
    let path = repo_root.join(CONFIG_FILE_NAME);
    let raw = match std::fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(RemandConfig::default()),
        Err(err) => return Err(ConfigError::Io { path, source: err }),
    };
    parse_config(&raw, &path)
}

pub fn parse_config(raw: &str, path: &Path) -> Result<RemandConfig, ConfigError> {
    let config: RemandConfig = toml::from_str(raw).map_err(|source| ConfigError::Parse {
        path: path.to_path_buf(),
        source,
    })?;
    if config.version != CONFIG_VERSION {
        return Err(ConfigError::UnsupportedVersion {
            found: config.version,
        });
    }
    if !VALID_TS_RUNNERS.contains(&config.adapters.ts.runner.as_str()) {
        return Err(ConfigError::InvalidTsRunner {
            found: config.adapters.ts.runner,
        });
    }
    Ok(config)
}

fn default_version() -> u32 {
    CONFIG_VERSION
}

fn default_max_issues() -> usize {
    10
}

fn default_true() -> bool {
    true
}

fn default_ignore_paths() -> Vec<String> {
    vec!["tests/adversarial/**".to_owned(), "fixtures/**".to_owned()]
}

fn default_diff_base() -> String {
    "HEAD".to_owned()
}

fn default_lock_configs() -> Vec<String> {
    [
        "remand.toml",
        ".oxlintrc*",
        "eslint.config.*",
        "vite.config.*",
        "vitest.config.*",
        "tsconfig*.json",
        "Cargo.toml",
        "pyproject.toml",
        "ruff.toml",
        ".golangci.yml",
        ".github/workflows/*",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn default_receipt_path() -> String {
    ".remand/receipt.json".to_owned()
}

fn default_allowed_comment_prefixes() -> Vec<String> {
    ["WHY", "INVARIANT", "SAFETY", "WARNING", "WAIVER"]
        .into_iter()
        .map(str::to_owned)
        .collect()
}

fn default_max_file_lines() -> usize {
    500
}

fn default_max_files_per_dir() -> usize {
    20
}

fn default_ts_runner() -> String {
    "auto".to_owned()
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
