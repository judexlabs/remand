use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use remand_adapters::tools::{ToolError, ToolId, ToolProvisioner, ToolResolution, ToolStatusEntry};
use remand_adapters::{CommandOutput, CommandRunner, CommandSpec, ProcessError};
use remand_core::config::RemandConfig;

pub struct FakeRunner {
    existing: Vec<String>,
    responses: Mutex<VecDeque<Result<CommandOutput, ProcessError>>>,
    calls: Mutex<Vec<CommandSpec>>,
}

impl FakeRunner {
    pub fn new(existing: &[&str], responses: Vec<Result<CommandOutput, ProcessError>>) -> Self {
        Self {
            existing: existing.iter().map(|s| (*s).to_owned()).collect(),
            responses: Mutex::new(VecDeque::from(responses)),
            calls: Mutex::new(Vec::new()),
        }
    }

    pub fn recorded_calls(&self) -> Vec<CommandSpec> {
        match self.calls.lock() {
            Ok(guard) => guard.clone(),
            Err(err) => panic!("calls mutex poisoned: {err}"),
        }
    }
}

impl CommandRunner for FakeRunner {
    fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, ProcessError> {
        match self.calls.lock() {
            Ok(mut guard) => guard.push(spec.clone()),
            Err(err) => panic!("calls mutex poisoned: {err}"),
        }
        let mut queue = match self.responses.lock() {
            Ok(guard) => guard,
            Err(err) => panic!("responses mutex poisoned: {err}"),
        };
        queue.pop_front().unwrap_or_else(|| {
            Err(ProcessError::NotFound {
                program: spec.program.display().to_string(),
            })
        })
    }

    fn exists(&self, program: &Path, _cwd: &Path) -> bool {
        let raw = program.to_string_lossy();
        self.existing.iter().any(|entry| {
            entry == raw.as_ref()
                || program
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| entry == name)
        })
    }
}

type ToolOutcomeFn = Arc<dyn Fn() -> Result<ToolResolution, ToolError> + Send + Sync>;

pub struct FakeToolProvisioner {
    outcomes: BTreeMap<String, ToolOutcomeFn>,
    requests: Mutex<Vec<(ToolId, bool)>>,
}

impl FakeToolProvisioner {
    pub fn with_defaults(cache_root: &Path) -> Self {
        let oxc_root = cache_root.join("npm").join("oxc").join("slot");
        let entries: Vec<(&str, ToolResolution)> = vec![
            (
                "oxc",
                ToolResolution {
                    bin_path: oxc_root.join("node_modules").join(".bin").join("oxlint"),
                    root_dir: oxc_root,
                    version: "1.98.0".to_owned(),
                    provider: "npm",
                },
            ),
            (
                "ruff",
                ToolResolution {
                    bin_path: cache_root
                        .join("binary")
                        .join("ruff")
                        .join("slot")
                        .join("ruff"),
                    root_dir: cache_root.join("binary").join("ruff").join("slot"),
                    version: "0.17.8".to_owned(),
                    provider: "binary",
                },
            ),
            (
                "golangci-lint",
                ToolResolution {
                    bin_path: cache_root
                        .join("binary")
                        .join("golangci-lint")
                        .join("slot")
                        .join("golangci-lint"),
                    root_dir: cache_root.join("binary").join("golangci-lint").join("slot"),
                    version: "2.16.0".to_owned(),
                    provider: "binary",
                },
            ),
            (
                "cargo",
                ToolResolution {
                    bin_path: PathBuf::from("cargo"),
                    root_dir: PathBuf::new(),
                    version: "system".to_owned(),
                    provider: "system",
                },
            ),
            (
                "gofmt",
                ToolResolution {
                    bin_path: PathBuf::from("gofmt"),
                    root_dir: PathBuf::new(),
                    version: "system".to_owned(),
                    provider: "system",
                },
            ),
        ];
        let outcomes = entries
            .into_iter()
            .map(|(id, res)| {
                let f: ToolOutcomeFn = Arc::new(move || Ok(res.clone()));
                (id.to_owned(), f)
            })
            .collect();
        Self {
            outcomes,
            requests: Mutex::new(Vec::new()),
        }
    }

    pub fn with_override<F>(mut self, id: &str, factory: F) -> Self
    where
        F: Fn() -> Result<ToolResolution, ToolError> + Send + Sync + 'static,
    {
        self.outcomes.insert(id.to_owned(), Arc::new(factory));
        self
    }

    pub fn recorded_requests(&self) -> Vec<(ToolId, bool)> {
        match self.requests.lock() {
            Ok(guard) => guard.clone(),
            Err(err) => panic!("requests mutex poisoned: {err}"),
        }
    }
}

impl ToolProvisioner for FakeToolProvisioner {
    fn resolve(
        &self,
        id: &ToolId,
        _config: &RemandConfig,
        offline: bool,
    ) -> Result<ToolResolution, ToolError> {
        match self.requests.lock() {
            Ok(mut guard) => guard.push((id.clone(), offline)),
            Err(err) => panic!("requests mutex poisoned: {err}"),
        }
        let key = id.id_str();
        match self.outcomes.get(&key) {
            Some(factory) => factory(),
            None => Err(ToolError::OfflineOrDisabled {
                tool: key,
                detail: "not stubbed in FakeToolProvisioner".to_owned(),
            }),
        }
    }

    fn sync(
        &self,
        _ids: &[ToolId],
        _config: &RemandConfig,
    ) -> Result<Vec<ToolStatusEntry>, ToolError> {
        Ok(Vec::new())
    }

    fn status(&self, _ids: &[ToolId], _config: &RemandConfig) -> Vec<ToolStatusEntry> {
        Vec::new()
    }

    fn clean(&self, _config: &RemandConfig) -> Result<usize, ToolError> {
        Ok(0)
    }
}

pub fn write_file(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        panic!("create_dir_all failed for {}: {err}", parent.display());
    }
    if let Err(err) = std::fs::write(&path, content) {
        panic!("write failed for {}: {err}", path.display());
    }
}

pub fn ok_out(stdout: &str) -> Result<CommandOutput, ProcessError> {
    Ok(CommandOutput {
        status: 0,
        stdout: stdout.to_owned(),
        stderr: String::new(),
    })
}
