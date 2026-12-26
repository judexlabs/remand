use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use remand_core::config::{Mode, OutputFormat};

#[derive(Debug, Parser)]
#[command(
    name = "remand",
    version,
    about = "Agent-first static lint, format, and integrity gate for humans and agents"
)]
pub struct Cli {
    /// Control progress output on stderr (`auto` uses TTY live view or plain milestones).
    #[arg(long, value_enum, global = true, default_value_t = ProgressArg::Auto)]
    pub progress: ProgressArg,
    /// Stream live subprocess logs and detailed progress updates to stderr.
    #[arg(short, long, global = true, conflicts_with = "quiet")]
    pub verbose: bool,
    /// Suppress all progress and milestone output on stderr.
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum ProgressArg {
    #[default]
    Auto,
    Tty,
    Plain,
    Never,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Run governance, tree-sitter guard, lint, format check, and ratchet checks.
    Check(CheckArgs),
    /// Run governance, tree-sitter guard, lint, and ratchet checks without formatting.
    Lint(CheckArgs),
    /// Format repository files (or verify formatting with --check).
    Fmt(FmtArgs),
    /// Inspect, sync, or clean managed tool bundles in the user cache.
    Tools(ToolsArgs),
    /// Initialize remand.toml, .gitignore entry, and agent/git hooks.
    Init(InitArgs),
    /// Inspect, tighten (sync), or snapshot unidirectional ratchet baselines.
    Ratchet(RatchetArgs),
    /// Print full catalog metadata and remediation guidance for a rule ID.
    Explain(ExplainArgs),
    /// Run a stdio JSON-RPC 2.0 MCP server.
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
    pub max_issues: Option<usize>,
    #[arg(long)]
    pub all: bool,
    #[arg(long)]
    pub fix: bool,
    #[arg(long)]
    pub offline: bool,
}

#[derive(Debug, clap::Args)]
pub struct FmtArgs {
    #[arg(long)]
    pub check: bool,
    #[arg(long)]
    pub changed: bool,
    #[arg(long)]
    pub staged: bool,
    #[arg(long, value_enum, default_value_t = FormatArg::Compact)]
    pub format: FormatArg,
    #[arg(long)]
    pub offline: bool,
}

#[derive(Debug, clap::Args)]
pub struct ToolsArgs {
    #[arg(value_enum)]
    pub action: ToolsAction,
    #[arg(long, value_enum, default_value_t = FormatArg::Compact)]
    pub format: FormatArg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ToolsAction {
    Status,
    Sync,
    Clean,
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
    #[arg(long)]
    pub sync_tools: bool,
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
            "--max-issues",
            "5",
            "--all",
            "--fix",
            "--offline",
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
                max_issues: Some(5),
                all: true,
                fix: true,
                offline: true,
            })
        ));

        let lint = match Cli::try_parse_from(["remand", "lint", "--fix", "--changed", "--offline"])
        {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse lint: {err}"),
        };
        assert!(matches!(
            lint.command,
            Commands::Lint(CheckArgs {
                mode: None,
                format: FormatArg::Compact,
                changed: true,
                staged: false,
                fast: false,
                base: None,
                max_issues: None,
                all: false,
                fix: true,
                offline: true,
            })
        ));

        let fmt = match Cli::try_parse_from([
            "remand",
            "fmt",
            "--check",
            "--changed",
            "--format",
            "json",
            "--offline",
        ]) {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse fmt: {err}"),
        };
        assert!(matches!(
            fmt.command,
            Commands::Fmt(FmtArgs {
                check: true,
                changed: true,
                staged: false,
                format: FormatArg::Json,
                offline: true,
            })
        ));

        let tools_status =
            match Cli::try_parse_from(["remand", "tools", "status", "--format", "json"]) {
                Ok(cli) => cli,
                Err(err) => panic!("failed to parse tools status: {err}"),
            };
        assert!(matches!(
            tools_status.command,
            Commands::Tools(ToolsArgs {
                action: ToolsAction::Status,
                format: FormatArg::Json,
            })
        ));

        let tools_sync = match Cli::try_parse_from(["remand", "tools", "sync"]) {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse tools sync: {err}"),
        };
        assert!(matches!(
            tools_sync.command,
            Commands::Tools(ToolsArgs {
                action: ToolsAction::Sync,
                format: FormatArg::Compact,
            })
        ));

        let tools_clean = match Cli::try_parse_from(["remand", "tools", "clean"]) {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse tools clean: {err}"),
        };
        assert!(matches!(
            tools_clean.command,
            Commands::Tools(ToolsArgs {
                action: ToolsAction::Clean,
                format: FormatArg::Compact,
            })
        ));

        let init = match Cli::try_parse_from([
            "remand",
            "init",
            "--harness",
            "claude,cursor,codex,antigravity,git",
            "--preset",
            "strict",
            "--sync-tools",
        ]) {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse init: {err}"),
        };
        let init_args = match init.command {
            Commands::Init(args) => args,
            other => panic!("expected Init command, got {other:?}"),
        };
        assert_eq!(init_args.preset, PresetArg::Strict);
        assert!(init_args.sync_tools);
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

        assert!(Cli::try_parse_from(["remand", "test"]).is_err());
        assert!(Cli::try_parse_from(["remand", "check", "--require-evidence"]).is_err());
        assert!(Cli::try_parse_from(["remand", "check", "--bogus-flag"]).is_err());

        let verbose_before = match Cli::try_parse_from(["remand", "--verbose", "check"]) {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse --verbose before subcommand: {err}"),
        };
        assert!(verbose_before.verbose);
        assert!(!verbose_before.quiet);
        assert_eq!(verbose_before.progress, ProgressArg::Auto);

        let verbose_after =
            match Cli::try_parse_from(["remand", "check", "-v", "--progress", "plain"]) {
                Ok(cli) => cli,
                Err(err) => panic!("failed to parse -v --progress plain: {err}"),
            };
        assert!(verbose_after.verbose);
        assert_eq!(verbose_after.progress, ProgressArg::Plain);

        let quiet_fmt = match Cli::try_parse_from(["remand", "fmt", "-q"]) {
            Ok(cli) => cli,
            Err(err) => panic!("failed to parse fmt -q: {err}"),
        };
        assert!(quiet_fmt.quiet);
        assert!(!quiet_fmt.verbose);

        assert!(Cli::try_parse_from(["remand", "check", "-v", "-q"]).is_err());
        assert!(Cli::try_parse_from(["remand", "check", "--progress", "invalid"]).is_err());
    }
}
