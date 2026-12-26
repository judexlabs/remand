mod cli;
mod cmd_check;
mod cmd_explain;
mod cmd_fmt;
mod cmd_init;
mod cmd_mcp;
mod cmd_ratchet;
mod cmd_tools;
mod progress;
mod runner;

use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use cli::{Cli, Commands};
use cmd_check::CheckOptions;
use cmd_fmt::FmtOptions;
use progress::{CliProgress, CliProgressConfig};
use remand_core::progress::ProgressReporter;
use runner::{EXIT_ERROR, EXIT_PASS, resolve_repo_root};

fn main() -> ExitCode {
    let parsed = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            let code = if err.use_stderr() {
                EXIT_ERROR
            } else {
                EXIT_PASS
            };
            if let Err(print_err) = err.print() {
                eprintln!("{print_err}");
            }
            return exit_code_from_i32(code);
        }
    };

    let cwd = match std::env::current_dir() {
        Ok(dir) => dir,
        Err(err) => {
            eprintln!("failed to determine current directory: {err}");
            return exit_code_from_i32(EXIT_ERROR);
        }
    };
    let repo_root = resolve_repo_root(&cwd);

    let force_silent = matches!(parsed.command, Commands::Mcp(_) | Commands::Explain(_));
    let progress = CliProgress::stderr(CliProgressConfig {
        mode: parsed.progress,
        verbose: parsed.verbose,
        quiet: parsed.quiet,
        force_silent,
    });
    let reporter: Arc<dyn ProgressReporter> = progress.clone();

    let result = match parsed.command {
        Commands::Check(args) => cmd_check::run_check_with_progress(
            &repo_root,
            &CheckOptions {
                mode: args.mode.map(Into::into),
                format: args.format.into(),
                changed: args.changed,
                staged: args.staged,
                fast: args.fast,
                base: args.base,
                max_issues: args.max_issues,
                all: args.all,
                include_fmt: true,
                fix: args.fix,
                offline: args.offline,
            },
            &progress,
        ),
        Commands::Lint(args) => cmd_check::run_check_with_progress(
            &repo_root,
            &CheckOptions {
                mode: args.mode.map(Into::into),
                format: args.format.into(),
                changed: args.changed,
                staged: args.staged,
                fast: args.fast,
                base: args.base,
                max_issues: args.max_issues,
                all: args.all,
                include_fmt: false,
                fix: args.fix,
                offline: args.offline,
            },
            &progress,
        ),
        Commands::Fmt(args) => cmd_fmt::run_fmt_with_progress(
            &repo_root,
            &FmtOptions {
                check: args.check,
                changed: args.changed,
                staged: args.staged,
                format: args.format.into(),
                offline: args.offline,
            },
            &progress,
        ),
        Commands::Tools(args) => {
            cmd_tools::run_tools_with_progress(&repo_root, args.action, args.format, reporter).map(
                |(code, out)| {
                    progress.finish();
                    println!("{out}");
                    code
                },
            )
        }
        Commands::Init(args) => cmd_init::run_init_with_progress(
            &repo_root,
            &args.harness,
            args.preset,
            args.sync_tools,
            reporter,
        )
        .map(|out| {
            progress.finish();
            println!("{out}");
            EXIT_PASS
        }),
        Commands::Ratchet(args) => cmd_ratchet::run_ratchet_with_progress(
            &repo_root,
            args.action,
            args.mode.map(Into::into),
            reporter.as_ref(),
        )
        .map(|(code, out)| {
            progress.finish();
            println!("{out}");
            code
        }),
        Commands::Explain(args) => cmd_explain::run_explain(&args.rule_id).map(|out| {
            progress.finish();
            println!("{out}");
            EXIT_PASS
        }),
        Commands::Mcp(args) => {
            let mcp_root = args
                .root
                .map_or_else(|| repo_root.clone(), |p| resolve_repo_root(&p));
            cmd_mcp::run_mcp(&mcp_root)
        }
    };

    progress.finish();
    match result {
        Ok(code) => exit_code_from_i32(code),
        Err(err) => {
            eprintln!("error: {err}");
            exit_code_from_i32(err.exit_code())
        }
    }
}

fn exit_code_from_i32(code: i32) -> ExitCode {
    ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(3))
}
