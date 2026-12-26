//! Shared progress reporting contract for CLI, core scans, guards, and adapters.

use std::time::Duration;

/// Structured progress event emitted during long-running operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgressEvent {
    TaskStart { id: String, label: String },
    TaskUpdate { id: String, detail: String },
    TaskFinish { id: String, summary: String },
    LogLine { source: String, line: String },
}

/// Sink for non-blocking progress and live log events.
pub trait ProgressReporter: Send + Sync {
    fn emit(&self, event: ProgressEvent);

    fn wants_stream_lines(&self) -> bool {
        true
    }
}

/// Zero-overhead reporter used by library defaults, tests, quiet mode, and MCP.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopProgress;

impl ProgressReporter for NoopProgress {
    fn emit(&self, _event: ProgressEvent) {}

    fn wants_stream_lines(&self) -> bool {
        false
    }
}

/// Format an elapsed duration concisely for progress labels.
pub fn format_duration(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis < 1_000 {
        return format!("{millis}ms");
    }
    let total_secs = duration.as_secs();
    if total_secs < 60 {
        return format!("{:.1}s", duration.as_secs_f64());
    }
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}m {secs}s")
}

/// Format a byte count concisely for download progress labels.
pub fn format_bytes(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * 1024;
    if bytes < KIB {
        format!("{bytes} B")
    } else if bytes < MIB {
        format!("{:.1} KB", bytes as f64 / KIB as f64)
    } else {
        format!("{:.1} MB", bytes as f64 / MIB as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_duration_scales_across_ms_seconds_and_minutes() {
        assert_eq!(format_duration(Duration::from_millis(0)), "0ms");
        assert_eq!(format_duration(Duration::from_millis(42)), "42ms");
        assert_eq!(format_duration(Duration::from_millis(999)), "999ms");
        assert_eq!(format_duration(Duration::from_millis(1_000)), "1.0s");
        assert_eq!(format_duration(Duration::from_millis(12_340)), "12.3s");
        assert_eq!(format_duration(Duration::from_secs(60)), "1m 0s");
        assert_eq!(format_duration(Duration::from_secs(125)), "2m 5s");
    }

    #[test]
    fn format_bytes_scales_across_bytes_kb_and_mb() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(format_bytes(5 * 1024 * 1024 + 512 * 1024), "5.5 MB");
    }

    #[test]
    fn noop_progress_disables_streaming_and_accepts_events() {
        let reporter = NoopProgress;
        assert!(!reporter.wants_stream_lines());
        reporter.emit(ProgressEvent::TaskStart {
            id: "t".to_owned(),
            label: "task".to_owned(),
        });
        reporter.emit(ProgressEvent::TaskUpdate {
            id: "t".to_owned(),
            detail: "running".to_owned(),
        });
        reporter.emit(ProgressEvent::LogLine {
            source: "clippy".to_owned(),
            line: "Compiling foo".to_owned(),
        });
        reporter.emit(ProgressEvent::TaskFinish {
            id: "t".to_owned(),
            summary: "ok".to_owned(),
        });
    }
}
