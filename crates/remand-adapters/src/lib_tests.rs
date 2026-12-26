use std::sync::{Arc, Mutex};

use super::*;

struct RecordingAdapter {
    calls: Mutex<Vec<(&'static str, bool, bool)>>,
}

impl RecordingAdapter {
    fn new() -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl LanguageAdapter for RecordingAdapter {
    fn language(&self) -> &str {
        "ts"
    }

    fn lint(
        &self,
        _stack: &DetectedStack,
        _config: &RemandConfig,
        opts: &AdapterRunOptions<'_>,
    ) -> AdapterCheckOutput {
        if let Ok(mut guard) = self.calls.lock() {
            guard.push(("lint", opts.fix, false));
        }
        AdapterCheckOutput::default()
    }

    fn fmt(
        &self,
        _stack: &DetectedStack,
        _config: &RemandConfig,
        check_only: bool,
        opts: &AdapterRunOptions<'_>,
    ) -> Vec<Diagnostic> {
        if let Ok(mut guard) = self.calls.lock() {
            guard.push(("fmt", opts.fix, check_only));
        }
        Vec::new()
    }
}

struct SharedAdapter(Arc<RecordingAdapter>);

impl LanguageAdapter for SharedAdapter {
    fn language(&self) -> &str {
        self.0.language()
    }

    fn lint(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        opts: &AdapterRunOptions<'_>,
    ) -> AdapterCheckOutput {
        self.0.lint(stack, config, opts)
    }

    fn fmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
        opts: &AdapterRunOptions<'_>,
    ) -> Vec<Diagnostic> {
        self.0.fmt(stack, config, check_only, opts)
    }
}

#[test]
fn run_adapters_check_with_respects_include_fmt_and_fix() {
    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: PathBuf::from("."),
        scope: ".".to_owned(),
    };
    let cfg = RemandConfig::default();

    let rec_no_fmt = Arc::new(RecordingAdapter::new());
    let opts_no_fmt = AdapterRunOptions {
        repo_root: Path::new("."),
        changed_files: None,
        fix: false,
        include_fmt: false,
        offline: false,
    };
    let _ = run_adapters_check_with(
        std::slice::from_ref(&stack),
        &cfg,
        &opts_no_fmt,
        &NoopProgress,
        |_| Some(Box::new(SharedAdapter(Arc::clone(&rec_no_fmt)))),
    );
    assert_eq!(
        rec_no_fmt
            .calls
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default(),
        vec![("lint", false, false)]
    );

    let rec_check = Arc::new(RecordingAdapter::new());
    let opts_check = AdapterRunOptions {
        include_fmt: true,
        ..opts_no_fmt
    };
    let _ = run_adapters_check_with(
        std::slice::from_ref(&stack),
        &cfg,
        &opts_check,
        &NoopProgress,
        |_| Some(Box::new(SharedAdapter(Arc::clone(&rec_check)))),
    );
    let mut check_calls = rec_check
        .calls
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    check_calls.sort_unstable();
    assert_eq!(
        check_calls,
        vec![("fmt", false, true), ("lint", false, false)]
    );

    let rec_fix = Arc::new(RecordingAdapter::new());
    let opts_fix = AdapterRunOptions {
        fix: true,
        include_fmt: true,
        ..opts_no_fmt
    };
    let _ = run_adapters_check_with(
        std::slice::from_ref(&stack),
        &cfg,
        &opts_fix,
        &NoopProgress,
        |_| Some(Box::new(SharedAdapter(Arc::clone(&rec_fix)))),
    );
    assert_eq!(
        rec_fix.calls.lock().map(|g| g.clone()).unwrap_or_default(),
        vec![("lint", true, false), ("fmt", true, false)]
    );
}
