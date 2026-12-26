use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use remand_core::progress::{ProgressEvent, ProgressReporter};

use super::{CliProgress, CliProgressConfig, ResolvedProgressMode, resolve_progress_mode};
use crate::cli::ProgressArg;

struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

impl Write for SharedBuffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut guard = self.0.lock().unwrap_or_else(|p| p.into_inner());
        guard.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn make_progress(
    mode: ResolvedProgressMode,
    verbose: bool,
    heartbeat_interval: Duration,
) -> (Arc<CliProgress>, Arc<Mutex<Vec<u8>>>) {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let progress = CliProgress::with_writer(
        mode,
        verbose,
        false,
        heartbeat_interval,
        Box::new(SharedBuffer(Arc::clone(&buf))),
    );
    (progress, buf)
}

fn take_text(buf: &Arc<Mutex<Vec<u8>>>) -> String {
    let bytes = buf.lock().unwrap_or_else(|p| p.into_inner()).clone();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn resolve_progress_mode_handles_auto_overrides_quiet_and_force_silent() {
    let auto = CliProgressConfig {
        mode: ProgressArg::Auto,
        verbose: false,
        quiet: false,
        force_silent: false,
    };
    assert_eq!(
        resolve_progress_mode(&auto, true, false, Some("xterm-256color")),
        ResolvedProgressMode::Tty
    );
    assert_eq!(
        resolve_progress_mode(&auto, false, false, Some("xterm-256color")),
        ResolvedProgressMode::Plain
    );
    assert_eq!(
        resolve_progress_mode(&auto, true, true, Some("xterm-256color")),
        ResolvedProgressMode::Plain
    );
    assert_eq!(
        resolve_progress_mode(&auto, true, false, Some("dumb")),
        ResolvedProgressMode::Plain
    );

    let forced_tty = CliProgressConfig {
        mode: ProgressArg::Tty,
        ..auto
    };
    assert_eq!(
        resolve_progress_mode(&forced_tty, false, true, Some("dumb")),
        ResolvedProgressMode::Tty
    );

    let forced_plain = CliProgressConfig {
        mode: ProgressArg::Plain,
        ..auto
    };
    assert_eq!(
        resolve_progress_mode(&forced_plain, true, false, Some("xterm-256color")),
        ResolvedProgressMode::Plain
    );

    let never = CliProgressConfig {
        mode: ProgressArg::Never,
        ..auto
    };
    assert_eq!(
        resolve_progress_mode(&never, true, false, Some("xterm-256color")),
        ResolvedProgressMode::Never
    );

    let quiet = CliProgressConfig {
        mode: ProgressArg::Tty,
        quiet: true,
        ..auto
    };
    assert_eq!(
        resolve_progress_mode(&quiet, true, false, Some("xterm-256color")),
        ResolvedProgressMode::Never
    );

    let mcp_silent = CliProgressConfig {
        mode: ProgressArg::Tty,
        verbose: true,
        quiet: false,
        force_silent: true,
    };
    assert_eq!(
        resolve_progress_mode(&mcp_silent, true, false, Some("xterm-256color")),
        ResolvedProgressMode::Never
    );
}

#[test]
fn plain_mode_emits_milestones_and_deterministic_heartbeat_without_sleeping() {
    let (progress, buf) = make_progress(ResolvedProgressMode::Plain, false, Duration::from_secs(5));
    progress.emit(ProgressEvent::TaskStart {
        id: "rust:.:lint".to_owned(),
        label: "rust (.) lint".to_owned(),
    });
    progress.emit(ProgressEvent::TaskUpdate {
        id: "rust:.:lint".to_owned(),
        detail: "Compiling remand-core v0.2.0".to_owned(),
    });
    progress.emit(ProgressEvent::LogLine {
        source: "cargo clippy".to_owned(),
        line: "Compiling remand-core v0.2.0".to_owned(),
    });

    let before_heartbeat = take_text(&buf);
    assert!(before_heartbeat.contains("[remand] -> rust (.) lint\n"));
    assert!(!before_heartbeat.contains("[cargo clippy]"));

    progress.tick_at(Instant::now() + Duration::from_secs(6));
    let after_heartbeat = take_text(&buf);
    assert!(after_heartbeat.contains("[remand] ... still running"));
    assert!(after_heartbeat.contains("rust (.) lint"));
    assert!(after_heartbeat.contains("Compiling remand-core v0.2.0"));

    progress.emit(ProgressEvent::TaskFinish {
        id: "rust:.:lint".to_owned(),
        summary: "0 issues".to_owned(),
    });
    progress.finish();
    let final_text = take_text(&buf);
    assert!(final_text.contains("[remand] ok rust (.) lint (0 issues, "));
}

#[test]
fn verbose_mode_streams_log_lines_and_never_mode_is_silent() {
    let (verbose_plain, plain_buf) =
        make_progress(ResolvedProgressMode::Plain, true, Duration::ZERO);
    verbose_plain.emit(ProgressEvent::TaskStart {
        id: "t1".to_owned(),
        label: "tool sync".to_owned(),
    });
    verbose_plain.emit(ProgressEvent::TaskUpdate {
        id: "t1".to_owned(),
        detail: "downloading 1.0 MB / 2.0 MB".to_owned(),
    });
    verbose_plain.emit(ProgressEvent::LogLine {
        source: "oxlint".to_owned(),
        line: "Found 0 warnings".to_owned(),
    });
    verbose_plain.finish();
    let plain_out = take_text(&plain_buf);
    assert!(plain_out.contains("tool sync: downloading 1.0 MB / 2.0 MB"));
    assert!(plain_out.contains("[remand] [oxlint] Found 0 warnings"));

    let (never, never_buf) = make_progress(ResolvedProgressMode::Never, true, Duration::ZERO);
    assert!(!never.wants_stream_lines());
    never.emit(ProgressEvent::TaskStart {
        id: "t1".to_owned(),
        label: "ignored".to_owned(),
    });
    never.emit(ProgressEvent::LogLine {
        source: "oxlint".to_owned(),
        line: "ignored".to_owned(),
    });
    never.finish();
    assert!(take_text(&never_buf).is_empty());
}

#[test]
fn tty_mode_draws_and_clears_block_on_finish() {
    let (progress, buf) = make_progress(ResolvedProgressMode::Tty, true, Duration::ZERO);
    progress.emit(ProgressEvent::TaskStart {
        id: "ts:.:lint".to_owned(),
        label: "ts (.) lint".to_owned(),
    });
    progress.emit(ProgressEvent::LogLine {
        source: "oxlint".to_owned(),
        line: "checking types".to_owned(),
    });
    progress.emit(ProgressEvent::TaskFinish {
        id: "ts:.:lint".to_owned(),
        summary: "0 issues".to_owned(),
    });
    progress.finish();

    let out = take_text(&buf);
    assert!(out.contains("ts (.) lint"));
    assert!(out.contains("[remand] [oxlint] checking types"));
    assert!(out.contains("[remand] ok ts (.) lint (0 issues, "));
    assert!(out.contains("\r\x1b[J"));
}
