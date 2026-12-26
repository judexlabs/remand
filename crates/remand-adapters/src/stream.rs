use std::io::{ErrorKind, Read};
use std::process::{Command, Stdio};

use remand_core::progress::{ProgressEvent, ProgressReporter};

use crate::process::{CommandOutput, CommandRunner, CommandSpec, ProcessError};

const READ_BUF_BYTES: usize = 4_096;
const MAX_PENDING_LINE_BYTES: usize = 4_096;

/// Execute a subprocess while streaming sanitized stderr lines live without altering raw output.
pub(crate) fn run_command_streaming(
    spec: &CommandSpec,
    on_stderr_line: &mut dyn FnMut(&str),
) -> Result<CommandOutput, ProcessError> {
    let mut child = Command::new(&spec.program)
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .envs(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| {
            let program = spec.program.display().to_string();
            if source.kind() == ErrorKind::NotFound {
                ProcessError::NotFound { program }
            } else {
                ProcessError::Spawn { program, source }
            }
        })?;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let (stdout_bytes, stderr_bytes) = std::thread::scope(|scope| {
        let stdout_handle = scope.spawn(move || -> Vec<u8> {
            let mut buf = Vec::new();
            if let Some(ref mut pipe) = stdout_pipe {
                drop(pipe.read_to_end(&mut buf));
            }
            buf
        });

        let mut stderr_buf = Vec::new();
        if let Some(ref mut pipe) = stderr_pipe {
            let mut chunk = [0u8; READ_BUF_BYTES];
            let mut pending: Vec<u8> = Vec::new();
            loop {
                let n = match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };
                stderr_buf.extend_from_slice(&chunk[..n]);
                for &byte in &chunk[..n] {
                    if byte == b'\n' || byte == b'\r' {
                        emit_pending_line(&mut pending, on_stderr_line);
                    } else if pending.len() < MAX_PENDING_LINE_BYTES {
                        pending.push(byte);
                    }
                }
            }
            emit_pending_line(&mut pending, on_stderr_line);
        }

        let out_buf = stdout_handle.join().unwrap_or_default();
        (out_buf, stderr_buf)
    });

    let status = child.wait().map_err(|source| ProcessError::Spawn {
        program: spec.program.display().to_string(),
        source,
    })?;

    Ok(CommandOutput {
        status: status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
        stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
    })
}

/// Run a command spec via `runner`, forwarding sanitized stderr lines when progress wants them.
pub(crate) fn run_spec_logged(
    runner: &dyn CommandRunner,
    progress: &dyn ProgressReporter,
    task_id: &str,
    source_label: &str,
    spec: &CommandSpec,
) -> Result<CommandOutput, ProcessError> {
    if !progress.wants_stream_lines() {
        return runner.run(spec);
    }
    runner.run_streaming(spec, &mut |line| {
        progress.emit(ProgressEvent::LogLine {
            source: source_label.to_owned(),
            line: line.to_owned(),
        });
        progress.emit(ProgressEvent::TaskUpdate {
            id: task_id.to_owned(),
            detail: line.to_owned(),
        });
    })
}

/// Strip ANSI CSI escape sequences and control characters from a streamed terminal line.
pub(crate) fn sanitize_stream_line(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            if let Some(next) = chars.next()
                && next == '['
            {
                for esc_ch in chars.by_ref() {
                    if ('@'..='~').contains(&esc_ch) {
                        break;
                    }
                }
            }
            continue;
        }
        if ch.is_control() {
            if ch == '\t' {
                out.push(' ');
            }
            continue;
        }
        out.push(ch);
    }
    out.trim().to_owned()
}

fn emit_pending_line(pending: &mut Vec<u8>, on_stderr_line: &mut dyn FnMut(&str)) {
    if pending.is_empty() {
        return;
    }
    let clean = {
        let decoded = String::from_utf8_lossy(pending);
        sanitize_stream_line(&decoded)
    };
    pending.clear();
    if !clean.is_empty() {
        on_stderr_line(&clean);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn sanitize_stream_line_strips_ansi_csi_and_control_chars() {
        assert_eq!(
            sanitize_stream_line("\x1b[1;32m   Compiling\x1b[0m remand-core v0.2.0\x07"),
            "Compiling remand-core v0.2.0"
        );
        assert_eq!(sanitize_stream_line("  \x1b[2K\tstep 1\x00 "), "step 1");
        assert_eq!(sanitize_stream_line("\x1b[31m\x1b[0m   "), "");
    }

    #[cfg(unix)]
    #[test]
    fn run_command_streaming_emits_cr_and_lf_lines_and_preserves_raw_stderr() {
        let script = "printf 'out1\\n'; printf '\\033[32mstep1\\033[0m\\rstep2\\nstep3' >&2; head -c 131072 /dev/zero | tr '\\0' 'x'";
        let spec = CommandSpec {
            program: PathBuf::from("sh"),
            args: vec!["-c".to_owned(), script.to_owned()],
            cwd: PathBuf::from("."),
            env: Vec::new(),
        };
        let mut seen = Vec::new();
        let out = match run_command_streaming(&spec, &mut |line| seen.push(line.to_owned())) {
            Ok(o) => o,
            Err(err) => panic!("run_command_streaming failed: {err}"),
        };
        assert_eq!(out.status, 0);
        assert_eq!(out.stdout.len(), 5 + 131_072);
        assert_eq!(out.stderr, "\x1b[32mstep1\x1b[0m\rstep2\nstep3");
        assert_eq!(seen, vec!["step1", "step2", "step3"]);
    }
}
