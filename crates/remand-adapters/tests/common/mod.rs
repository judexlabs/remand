use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;

use remand_adapters::{CommandOutput, CommandRunner, CommandSpec, ProcessError};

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
