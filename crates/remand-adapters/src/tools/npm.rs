use std::path::{Path, PathBuf};

use remand_core::config::NpmClient;
use remand_core::progress::{ProgressEvent, ProgressReporter};
use serde_json::json;

use super::ToolError;
use super::registry::{NpmToolSpec, OXC_LOCK_PACKAGE_JSON, OXC_LOCK_PACKAGE_LOCK_JSON};
use super::slot::is_exact_semver;
use crate::process::{CommandRunner, CommandSpec};
use crate::stream::run_spec_logged;

pub const MIN_NODE_VERSION: (u64, u64, u64) = (22, 18, 0);

pub fn verify_node_version(
    runner: &dyn CommandRunner,
    cwd: &Path,
    tool: &str,
) -> Result<String, ToolError> {
    let node = Path::new("node");
    if !runner.exists(node, cwd) {
        return Err(ToolError::MissingRuntime {
            tool: tool.to_owned(),
            runtime: "node >= 22.18.0".to_owned(),
            detail: "Node.js was not found on PATH; install Node.js >= 22.18.0".to_owned(),
        });
    }

    let out = runner
        .run(&CommandSpec {
            program: node.to_path_buf(),
            args: vec!["--version".to_owned()],
            cwd: cwd.to_path_buf(),
            env: Vec::new(),
        })
        .map_err(|err| ToolError::MissingRuntime {
            tool: tool.to_owned(),
            runtime: "node >= 22.18.0".to_owned(),
            detail: format!("failed to run `node --version`: {err}"),
        })?;
    if out.status != 0 {
        return Err(ToolError::MissingRuntime {
            tool: tool.to_owned(),
            runtime: "node >= 22.18.0".to_owned(),
            detail: format!("`node --version` exited with status {}", out.status),
        });
    }

    let raw = out.stdout.trim();
    let Some(parsed) = parse_node_version(raw) else {
        return Err(ToolError::MissingRuntime {
            tool: tool.to_owned(),
            runtime: "node >= 22.18.0".to_owned(),
            detail: format!("could not parse Node.js version `{raw}`"),
        });
    };
    if parsed < MIN_NODE_VERSION {
        return Err(ToolError::MissingRuntime {
            tool: tool.to_owned(),
            runtime: "node >= 22.18.0".to_owned(),
            detail: format!("found Node.js `{raw}`, but >= 22.18.0 is required"),
        });
    }
    Ok(raw.to_owned())
}

pub fn resolve_npm_client(
    preferred: NpmClient,
    runner: &dyn CommandRunner,
    cwd: &Path,
    use_embedded_lock: bool,
    tool: &str,
) -> Result<NpmClient, ToolError> {
    match preferred {
        NpmClient::Npm => ensure_client(NpmClient::Npm, runner, cwd, tool),
        NpmClient::Pnpm => ensure_client(NpmClient::Pnpm, runner, cwd, tool),
        NpmClient::Bun => ensure_client(NpmClient::Bun, runner, cwd, tool),
        NpmClient::Auto => {
            if use_embedded_lock && runner.exists(Path::new("npm"), cwd) {
                return Ok(NpmClient::Npm);
            }
            for candidate in [NpmClient::Npm, NpmClient::Pnpm, NpmClient::Bun] {
                if runner.exists(Path::new(client_program(candidate)), cwd) {
                    return Ok(candidate);
                }
            }
            Err(ToolError::MissingRuntime {
                tool: tool.to_owned(),
                runtime: "npm / pnpm / bun".to_owned(),
                detail: "no npm-compatible package client found on PATH".to_owned(),
            })
        }
    }
}

pub fn install_npm_bundle_with_progress(
    spec: &NpmToolSpec,
    preferred_client: NpmClient,
    staging_dir: &Path,
    runner: &dyn CommandRunner,
    progress: &dyn ProgressReporter,
) -> Result<String, ToolError> {
    verify_node_version(runner, staging_dir, &spec.id)?;
    let client = resolve_npm_client(
        preferred_client,
        runner,
        staging_dir,
        spec.use_embedded_lock,
        &spec.id,
    )?;

    let args = if spec.use_embedded_lock && client == NpmClient::Npm {
        write_file(&staging_dir.join("package.json"), OXC_LOCK_PACKAGE_JSON)?;
        write_file(
            &staging_dir.join("package-lock.json"),
            OXC_LOCK_PACKAGE_LOCK_JSON,
        )?;
        vec![
            "ci".to_owned(),
            "--ignore-scripts".to_owned(),
            "--no-audit".to_owned(),
            "--no-fund".to_owned(),
        ]
    } else {
        for (pkg, version) in &spec.packages {
            if !is_exact_semver(version) {
                return Err(ToolError::InstallFailed {
                    tool: spec.id.clone(),
                    detail: format!(
                        "npm package `{pkg}` version `{version}` must be an exact semver"
                    ),
                });
            }
        }
        let pkg_json = json!({
            "name": format!("remand-tool-{}", spec.id),
            "private": true,
            "version": "0.1.0",
            "dependencies": spec.packages,
        });
        let encoded =
            serde_json::to_string_pretty(&pkg_json).map_err(|err| ToolError::InstallFailed {
                tool: spec.id.clone(),
                detail: format!("failed to serialize package.json: {err}"),
            })?;
        write_file(&staging_dir.join("package.json"), &encoded)?;
        match client {
            NpmClient::Npm | NpmClient::Auto => vec![
                "install".to_owned(),
                "--ignore-scripts".to_owned(),
                "--no-audit".to_owned(),
                "--no-fund".to_owned(),
            ],
            NpmClient::Pnpm | NpmClient::Bun => {
                vec!["install".to_owned(), "--ignore-scripts".to_owned()]
            }
        }
    };

    let program = PathBuf::from(client_program(client));
    let subcmd = args.first().map_or("install", String::as_str);
    let task_id = format!("tool:{}", spec.id);
    progress.emit(ProgressEvent::TaskUpdate {
        id: task_id.clone(),
        detail: format!("running {} {subcmd}...", program.display()),
    });
    let cmd_spec = CommandSpec {
        program: program.clone(),
        args,
        cwd: staging_dir.to_path_buf(),
        env: Vec::new(),
    };
    let out = run_spec_logged(runner, progress, &task_id, &spec.id, &cmd_spec).map_err(|err| {
        ToolError::InstallFailed {
            tool: spec.id.clone(),
            detail: format!("failed to run `{}`: {err}", program.display()),
        }
    })?;
    if out.status != 0 {
        let detail = if !out.stderr.trim().is_empty() {
            out.stderr.trim()
        } else {
            out.stdout.trim()
        };
        return Err(ToolError::InstallFailed {
            tool: spec.id.clone(),
            detail: format!(
                "`{}` exited with status {}: {detail}",
                program.display(),
                out.status
            ),
        });
    }

    find_npm_bin_rel(staging_dir, &spec.bin_name).ok_or_else(|| ToolError::InstallFailed {
        tool: spec.id.clone(),
        detail: format!(
            "binary `{}` was not found under node_modules/.bin after install",
            spec.bin_name
        ),
    })
}

fn find_npm_bin_rel(root: &Path, bin_name: &str) -> Option<String> {
    find_npm_bin_rel_for(cfg!(windows), root, bin_name)
}

pub(crate) fn find_npm_bin_rel_for(
    is_windows: bool,
    root: &Path,
    bin_name: &str,
) -> Option<String> {
    let bin_dir = root.join("node_modules").join(".bin");
    let candidates: Vec<String> = if is_windows {
        if bin_name.ends_with(".exe") || bin_name.ends_with(".cmd") {
            vec![bin_name.to_owned()]
        } else {
            vec![format!("{bin_name}.exe"), format!("{bin_name}.cmd")]
        }
    } else {
        vec![bin_name.to_owned()]
    };
    for candidate in candidates {
        if bin_dir.join(&candidate).is_file() {
            return Some(format!("node_modules/.bin/{candidate}"));
        }
    }
    None
}

fn ensure_client(
    client: NpmClient,
    runner: &dyn CommandRunner,
    cwd: &Path,
    tool: &str,
) -> Result<NpmClient, ToolError> {
    let program = client_program(client);
    if runner.exists(Path::new(program), cwd) {
        Ok(client)
    } else {
        Err(ToolError::MissingRuntime {
            tool: tool.to_owned(),
            runtime: program.to_owned(),
            detail: format!("configured npm client `{program}` was not found on PATH"),
        })
    }
}

fn client_program(client: NpmClient) -> &'static str {
    match client {
        NpmClient::Auto | NpmClient::Npm => "npm",
        NpmClient::Pnpm => "pnpm",
        NpmClient::Bun => "bun",
    }
}

fn parse_node_version(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    Some((major, minor, patch))
}

fn write_file(path: &Path, content: &str) -> Result<(), ToolError> {
    std::fs::write(path, content).map_err(|source| ToolError::Io {
        path: path.to_path_buf(),
        source,
    })
}
