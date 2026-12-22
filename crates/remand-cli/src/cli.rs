use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use remand_core::config::{Mode, OutputFormat};

#[derive(Debug, Parser)]
#[command(
    name = "remand",
    version,
    about = "Unified code quality, integrity, and verification gate for humans and agents"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Run governance, evidence, tree-sitter guard, adapter, and ratchet checks.
    Check(CheckArgs),
    /// Format repository files (or verify formatting with --check).
    Fmt(FmtArgs),
    /// Execute detected test suites and write .remand/receipt.json.
    Test(TestArgs),
    /// Initialize remand.toml, .gitignore entry, and agent/git hooks.
    Init(InitArgs),
    /// Inspect, tighten (sync), or snapshot unidirectional ratchet baselines.
    Ratchet(RatchetArgs),
    /// Print full catalog metadata and remediation guidance for a rule ID.
    Explain(ExplainArgs),
    /// Run a read-only stdio JSON-RPC 2.0 MCP server.
    Mcp(McpArgs),
}

#[derive(Debug, clap::Args)]
pub struct CheckArgs {
    #[arg(long, value_enum)]
    pub mode: Option<ModeArg>,
    #[arg(long, value_enum, default_value_t = FormatArg::Compact)]
    pub format: FormatArg,
    #[arg(long)]
    pub changed: bool,
    #[arg(long)]
    pub staged: bool,
    #[arg(long)]
    pub fast: bool,
    #[arg(long)]
    pub base: Option<String>,
    #[arg(long)]
    pub require_evidence: bool,
    #[arg(long)]
    pub max_issues: Option<usize>,
    #[arg(long)]
    pub all: bool,
}

#[derive(Debug, clap::Args)]
pub struct FmtArgs {
    #[arg(long)]
    pub check: bool,
}

#[derive(Debug, clap::Args)]
pub struct TestArgs {
    #[arg(last = true)]
    pub extra_args: Vec<String>,
}

#[derive(Debug, clap::Args)]
pub struct InitArgs {
    #[arg(
        long,
        value_delimiter = ',',
        value_enum,
        default_values_t = [HarnessArg::Claude, HarnessArg::Git]
    )]
    pub harness: Vec<HarnessArg>,
    #[arg(long, value_enum, default_value_t = PresetArg::Standard)]
    pub preset: PresetArg,
}

#[derive(Debug, clap::Args)]
pub struct RatchetArgs {
    #[arg(value_enum)]
    pub action: RatchetAction,
    #[arg(long, value_enum)]
    pub mode: Option<ModeArg>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RatchetAction {
    Status,
    Sync,
    Snapshot,
}

#[derive(Debug, clap::Args)]
pub struct ExplainArgs {
    pub rule_id: String,
}

#[derive(Debug, clap::Args)]
pub struct McpArgs {
    /// Repository root path (defaults to current working directory's git root).
    #[arg(long)]
    pub root: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ModeArg {
    Agent,
    Human,
    Ci,
}

impl From<ModeArg> for Mode {
    fn from(value: ModeArg) -> Self {
        match value {
            ModeArg::Agent => Self::Agent,
            ModeArg::Human => Self::Human,
            ModeArg::Ci => Self::Ci,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FormatArg {
    Compact,
    Json,
    Sarif,
}

impl From<FormatArg> for OutputFormat {
    fn from(value: FormatArg) -> Self {
        match value {
            FormatArg::Compact => Self::Compact,
            FormatArg::Json => Self::Json,
            FormatArg::Sarif => Self::Sarif,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, ValueEnum)]
pub enum HarnessArg {
    Claude,
    Cursor,
    Codex,
    Antigravity,
    Git,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PresetArg {
    Strict,
    Standard,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_subcommands_and_flags() {
        let check = match Cli::try_parse_from([
            "remand",
            "check",
            "--mode",
            "agent",
            "--format",
            "sarif",
            "--changed",
            "--staged",
            "--fast",
            "--base",
            "origin/main",
            "--require-evidence",
            "--max-issues",
            "5",
            "--all",
        ]) {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse check: {err}"),
        };
        assert!(matches!(
            check.command,
            Commands::Check(CheckArgs {
                mode: Some(ModeArg::Agent),
                format: FormatArg::Sarif,
                changed: true,
                staged: true,
                fast: true,
                base: Some(_),
                require_evidence: true,
                max_issues: Some(5),
                all: true,
            })
        ));

        let init = match Cli::try_parse_from([
            "remand",
            "init",
            "--harness",
            "claude,cursor,codex,antigravity,git",
            "--preset",
            "strict",
        ]) {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse init: {err}"),
        };
        let init_args = match init.command {
            Commands::Init(args) => args,
            other => panic!("expected Init command, got {other:?}"),
        };
        assert_eq!(init_args.preset, PresetArg::Strict);
        assert_eq!(
            init_args.harness,
            vec![
                HarnessArg::Claude,
                HarnessArg::Cursor,
                HarnessArg::Codex,
                HarnessArg::Antigravity,
                HarnessArg::Git,
            ]
        );

        let test_cmd = match Cli::try_parse_from(["remand", "test", "--", "--nocapture"]) {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse test: {err}"),
        };
        let test_args = match test_cmd.command {
            Commands::Test(args) => args,
            other => panic!("expected Test command, got {other:?}"),
        };
        assert_eq!(test_args.extra_args, vec!["--nocapture"]);

        let ratchet =
            match Cli::try_parse_from(["remand", "ratchet", "snapshot", "--mode", "agent"]) {
                Ok(cli) => cli,
                Err(err) => panic!("failed to parse ratchet: {err}"),
            };
        assert!(matches!(
            ratchet.command,
            Commands::Ratchet(RatchetArgs {
                action: RatchetAction::Snapshot,
                mode: Some(ModeArg::Agent),
            })
        ));

        let explain = match Cli::try_parse_from(["remand", "explain", "RMD-TST-004"]) {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse explain: {err}"),
        };
        let explain_args = match explain.command {
            Commands::Explain(args) => args,
            other => panic!("expected Explain command, got {other:?}"),
        };
        assert_eq!(explain_args.rule_id, "RMD-TST-004");

        let mcp = match Cli::try_parse_from(["remand", "mcp", "--root", "repo"]) {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse mcp: {err}"),
        };
        let mcp_args = match mcp.command {
            Commands::Mcp(args) => args,
            other => panic!("expected Mcp command, got {other:?}"),
        };
        assert_eq!(mcp_args.root, Some(PathBuf::from("repo")));

        assert!(Cli::try_parse_from(["remand", "check", "--bogus-flag"]).is_err());
    }
}
