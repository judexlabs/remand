use std::io::{IsTerminal, Write};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use remand_core::progress::{ProgressEvent, ProgressReporter, format_duration};

use crate::cli::ProgressArg;

#[cfg(test)]
#[path = "progress_tests.rs"]
mod tests;

const SPINNER_FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const TTY_TICK_INTERVAL: Duration = Duration::from_millis(100);
const TTY_UPDATE_MIN_INTERVAL: Duration = Duration::from_millis(80);
const PLAIN_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
const PLAIN_TICK_POLL_INTERVAL: Duration = Duration::from_millis(500);
const MAX_VISIBLE_TTY_TASKS: usize = 6;
const MAX_TTY_LINE_CHARS: usize = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedProgressMode {
    Tty,
    Plain,
    Never,
}

#[derive(Debug, Clone, Copy)]
pub struct CliProgressConfig {
    pub mode: ProgressArg,
    pub verbose: bool,
    pub quiet: bool,
    pub force_silent: bool,
}

pub fn resolve_progress_mode(
    cfg: &CliProgressConfig,
    is_tty: bool,
    is_ci: bool,
    term: Option<&str>,
) -> ResolvedProgressMode {
    if cfg.force_silent || cfg.quiet || cfg.mode == ProgressArg::Never {
        return ResolvedProgressMode::Never;
    }
    match cfg.mode {
        ProgressArg::Tty => ResolvedProgressMode::Tty,
        ProgressArg::Plain => ResolvedProgressMode::Plain,
        ProgressArg::Never => ResolvedProgressMode::Never,
        ProgressArg::Auto => {
            if is_tty && !is_ci && term != Some("dumb") {
                ResolvedProgressMode::Tty
            } else {
                ResolvedProgressMode::Plain
            }
        }
    }
}

struct ActiveTask {
    id: String,
    label: String,
    detail: Option<String>,
    started: Instant,
}

struct ProgressState {
    writer: Box<dyn Write + Send>,
    started: Instant,
    active: Vec<ActiveTask>,
    completed_count: usize,
    last_plain_output: Instant,
    last_tty_draw: Option<Instant>,
    rendered_tty_lines: usize,
    spinner_tick: usize,
    finished: bool,
}

struct SharedState {
    mode: ResolvedProgressMode,
    verbose: bool,
    use_color: bool,
    heartbeat_interval: Duration,
    inner: Mutex<ProgressState>,
    wake: Condvar,
}

/// Thread-safe stderr progress renderer supporting interactive TTY and plain milestone modes.
pub struct CliProgress {
    shared: Arc<SharedState>,
    ticker: Mutex<Option<JoinHandle<()>>>,
}

impl CliProgress {
    pub fn stderr(cfg: CliProgressConfig) -> Arc<Self> {
        let is_tty = std::io::stderr().is_terminal();
        let is_ci = std::env::var("CI").is_ok_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
        let term = std::env::var("TERM").ok();
        let no_color = std::env::var_os("NO_COLOR").is_some();
        let mode = resolve_progress_mode(&cfg, is_tty, is_ci, term.as_deref());
        let use_color = mode == ResolvedProgressMode::Tty && !no_color;
        Self::with_writer(
            mode,
            cfg.verbose,
            use_color,
            PLAIN_HEARTBEAT_INTERVAL,
            Box::new(std::io::stderr()),
        )
    }

    pub fn with_writer(
        mode: ResolvedProgressMode,
        verbose: bool,
        use_color: bool,
        heartbeat_interval: Duration,
        writer: Box<dyn Write + Send>,
    ) -> Arc<Self> {
        let now = Instant::now();
        let shared = Arc::new(SharedState {
            mode,
            verbose,
            use_color,
            heartbeat_interval,
            inner: Mutex::new(ProgressState {
                writer,
                started: now,
                active: Vec::new(),
                completed_count: 0,
                last_plain_output: now,
                last_tty_draw: None,
                rendered_tty_lines: 0,
                spinner_tick: 0,
                finished: mode == ResolvedProgressMode::Never,
            }),
            wake: Condvar::new(),
        });

        let ticker_handle = if mode == ResolvedProgressMode::Never {
            None
        } else {
            let poll_interval = match mode {
                ResolvedProgressMode::Tty => TTY_TICK_INTERVAL,
                ResolvedProgressMode::Plain => PLAIN_TICK_POLL_INTERVAL.min(heartbeat_interval),
                ResolvedProgressMode::Never => Duration::ZERO,
            };
            if poll_interval.is_zero() {
                None
            } else {
                let shared_bg = Arc::clone(&shared);
                std::thread::Builder::new()
                    .name("remand-progress".to_owned())
                    .spawn(move || run_ticker(&shared_bg, poll_interval))
                    .ok()
            }
        };

        Arc::new(Self {
            shared,
            ticker: Mutex::new(ticker_handle),
        })
    }

    pub fn finish(&self) {
        let handle = {
            let mut state = self.shared.inner.lock().unwrap_or_else(|p| p.into_inner());
            if !state.finished {
                state.finished = true;
                if self.shared.mode == ResolvedProgressMode::Tty {
                    clear_tty_block(&mut state);
                    drop(state.writer.flush());
                }
                self.shared.wake.notify_all();
            }
            drop(state);
            self.ticker.lock().unwrap_or_else(|p| p.into_inner()).take()
        };
        if let Some(join_handle) = handle {
            drop(join_handle.join());
        }
    }

    #[cfg(test)]
    pub(crate) fn tick_at(&self, now: Instant) {
        let mut state = self.shared.inner.lock().unwrap_or_else(|p| p.into_inner());
        handle_tick(&self.shared, &mut state, now);
    }
}

impl Drop for CliProgress {
    fn drop(&mut self) {
        self.finish();
    }
}

impl ProgressReporter for CliProgress {
    fn emit(&self, event: ProgressEvent) {
        if self.shared.mode == ResolvedProgressMode::Never {
            return;
        }
        let now = Instant::now();
        let mut state = self.shared.inner.lock().unwrap_or_else(|p| p.into_inner());
        if state.finished {
            return;
        }

        match event {
            ProgressEvent::TaskStart { id, label } => {
                if let Some(existing) = state.active.iter_mut().find(|t| t.id == id) {
                    existing.label.clone_from(&label);
                    existing.started = now;
                } else {
                    state.active.push(ActiveTask {
                        id,
                        label: label.clone(),
                        detail: None,
                        started: now,
                    });
                }
                match self.shared.mode {
                    ResolvedProgressMode::Plain => {
                        write_line(&mut state, &format!("[remand] -> {label}"));
                        state.last_plain_output = now;
                    }
                    ResolvedProgressMode::Tty => {
                        render_tty_block(&mut state, self.shared.use_color, now);
                    }
                    ResolvedProgressMode::Never => {}
                }
            }
            ProgressEvent::TaskUpdate { id, detail } => {
                let mut label_for_verbose = None;
                let mut changed = false;
                if let Some(task) = state.active.iter_mut().find(|t| t.id == id)
                    && task.detail.as_deref() != Some(detail.as_str())
                {
                    task.detail = Some(detail.clone());
                    label_for_verbose = Some(task.label.clone());
                    changed = true;
                }
                if !changed {
                    return;
                }
                match self.shared.mode {
                    ResolvedProgressMode::Plain => {
                        if self.shared.verbose
                            && let Some(label) = label_for_verbose
                            && is_non_stream_update(&detail)
                        {
                            write_line(&mut state, &format!("[remand]   {label}: {detail}"));
                            state.last_plain_output = now;
                        }
                    }
                    ResolvedProgressMode::Tty => {
                        let should_draw = state
                            .last_tty_draw
                            .is_none_or(|prev| now.duration_since(prev) >= TTY_UPDATE_MIN_INTERVAL);
                        if should_draw {
                            render_tty_block(&mut state, self.shared.use_color, now);
                        }
                    }
                    ResolvedProgressMode::Never => {}
                }
            }
            ProgressEvent::TaskFinish { id, summary } => {
                let finished_task = state
                    .active
                    .iter()
                    .position(|t| t.id == id)
                    .map(|idx| state.active.remove(idx));
                state.completed_count += 1;
                let (label, elapsed) = match finished_task {
                    Some(task) => (task.label, now.saturating_duration_since(task.started)),
                    None => (id, Duration::ZERO),
                };
                match self.shared.mode {
                    ResolvedProgressMode::Plain => {
                        write_line(
                            &mut state,
                            &format!(
                                "[remand] ok {label} ({summary}, {})",
                                format_duration(elapsed)
                            ),
                        );
                        state.last_plain_output = now;
                    }
                    ResolvedProgressMode::Tty => {
                        if self.shared.verbose {
                            clear_tty_block(&mut state);
                            write_line(
                                &mut state,
                                &format!(
                                    "[remand] ok {label} ({summary}, {})",
                                    format_duration(elapsed)
                                ),
                            );
                        }
                        render_tty_block(&mut state, self.shared.use_color, now);
                    }
                    ResolvedProgressMode::Never => {}
                }
            }
            ProgressEvent::LogLine { source, line } => {
                if !self.shared.verbose {
                    return;
                }
                match self.shared.mode {
                    ResolvedProgressMode::Plain => {
                        write_line(&mut state, &format!("[remand] [{source}] {line}"));
                        state.last_plain_output = now;
                    }
                    ResolvedProgressMode::Tty => {
                        clear_tty_block(&mut state);
                        write_line(&mut state, &format!("[remand] [{source}] {line}"));
                        render_tty_block(&mut state, self.shared.use_color, now);
                    }
                    ResolvedProgressMode::Never => {}
                }
            }
        }
    }

    fn wants_stream_lines(&self) -> bool {
        self.shared.mode != ResolvedProgressMode::Never
    }
}

fn run_ticker(shared: &SharedState, poll_interval: Duration) {
    let mut state = shared.inner.lock().unwrap_or_else(|p| p.into_inner());
    while !state.finished {
        let (guard, _) = shared
            .wake
            .wait_timeout(state, poll_interval)
            .unwrap_or_else(|p| p.into_inner());
        state = guard;
        if state.finished {
            break;
        }
        handle_tick(shared, &mut state, Instant::now());
    }
}

fn handle_tick(shared: &SharedState, state: &mut ProgressState, now: Instant) {
    if state.finished || state.active.is_empty() {
        return;
    }
    match shared.mode {
        ResolvedProgressMode::Tty => {
            state.spinner_tick = state.spinner_tick.wrapping_add(1);
            render_tty_block(state, shared.use_color, now);
        }
        ResolvedProgressMode::Plain => {
            if !shared.heartbeat_interval.is_zero()
                && now.saturating_duration_since(state.last_plain_output)
                    >= shared.heartbeat_interval
            {
                let total = format_duration(now.saturating_duration_since(state.started));
                let summary = state
                    .active
                    .iter()
                    .take(4)
                    .map(|task| {
                        let elapsed = format_duration(now.saturating_duration_since(task.started));
                        match task.detail.as_deref() {
                            Some(detail) if !detail.is_empty() => {
                                format!(
                                    "{} ({elapsed} — {})",
                                    task.label,
                                    truncate_chars(detail, 40)
                                )
                            }
                            _ => format!("{} ({elapsed})", task.label),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let suffix = if state.active.len() > 4 {
                    format!(", +{} more", state.active.len() - 4)
                } else {
                    String::new()
                };
                write_line(
                    state,
                    &format!("[remand] ... still running ({total}): {summary}{suffix}"),
                );
                state.last_plain_output = now;
            }
        }
        ResolvedProgressMode::Never => {}
    }
}

fn is_non_stream_update(detail: &str) -> bool {
    detail.starts_with("downloading")
        || detail.starts_with("verifying")
        || detail.starts_with("extracting")
        || detail.starts_with("running ")
        || detail.starts_with("waiting for ")
        || detail.starts_with("oxlint")
        || detail.ends_with(" files")
}

fn render_tty_block(state: &mut ProgressState, use_color: bool, now: Instant) {
    clear_tty_block(state);
    if state.active.is_empty() {
        drop(state.writer.flush());
        state.last_tty_draw = Some(now);
        return;
    }

    let frame = SPINNER_FRAMES[state.spinner_tick % SPINNER_FRAMES.len()];
    let total_tasks = state.completed_count + state.active.len();
    let elapsed = format_duration(now.saturating_duration_since(state.started));
    let header_raw = format!(
        "{frame} [{}/{total_tasks}] Running ({elapsed})",
        state.completed_count
    );
    let header = if use_color {
        format!(
            "\x1b[36m{}\x1b[0m",
            truncate_chars(&header_raw, MAX_TTY_LINE_CHARS)
        )
    } else {
        truncate_chars(&header_raw, MAX_TTY_LINE_CHARS)
    };

    let mut lines = Vec::with_capacity(state.active.len().min(MAX_VISIBLE_TTY_TASKS) + 2);
    lines.push(header);
    for task in state.active.iter().take(MAX_VISIBLE_TTY_TASKS) {
        let t_elapsed = format_duration(now.saturating_duration_since(task.started));
        let line_raw = match task.detail.as_deref() {
            Some(detail) if !detail.is_empty() => {
                format!("  · {} — {detail} ({t_elapsed})", task.label)
            }
            _ => format!("  · {} ({t_elapsed})", task.label),
        };
        lines.push(truncate_chars(&line_raw, MAX_TTY_LINE_CHARS));
    }
    if state.active.len() > MAX_VISIBLE_TTY_TASKS {
        lines.push(format!(
            "  · +{} more active",
            state.active.len() - MAX_VISIBLE_TTY_TASKS
        ));
    }

    for line in &lines {
        drop(writeln!(state.writer, "{line}"));
    }
    state.rendered_tty_lines = lines.len();
    state.last_tty_draw = Some(now);
    drop(state.writer.flush());
}

fn clear_tty_block(state: &mut ProgressState) {
    if state.rendered_tty_lines == 0 {
        return;
    }
    let count = state.rendered_tty_lines;
    drop(write!(state.writer, "\x1b[{count}A\r\x1b[J"));
    state.rendered_tty_lines = 0;
}

fn write_line(state: &mut ProgressState, line: &str) {
    drop(writeln!(state.writer, "{line}"));
    drop(state.writer.flush());
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        let keep = max_chars.saturating_sub(1);
        let prefix: String = head.chars().take(keep).collect();
        format!("{prefix}…")
    } else {
        head
    }
}
