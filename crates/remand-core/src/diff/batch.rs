use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use super::{DiffError, bytes_to_text, git_show_text};

/// Fetch text blobs for many git object specs using a single `git cat-file --batch` process.
pub(super) fn git_batch_show_text(
    toplevel: &Path,
    specs: &[String],
) -> Result<Vec<Option<String>>, DiffError> {
    if specs.is_empty() {
        return Ok(Vec::new());
    }

    let mut results: Vec<Option<String>> = vec![None; specs.len()];
    let mut batch_indices: Vec<usize> = Vec::with_capacity(specs.len());
    let mut batch_specs: Vec<&str> = Vec::with_capacity(specs.len());

    for (idx, spec) in specs.iter().enumerate() {
        // WHY: Specs containing CR/LF cannot be framed on `cat-file --batch` lines safely.
        if spec.contains('\n') || spec.contains('\r') {
            results[idx] = git_show_text(toplevel, spec)?;
        } else {
            batch_indices.push(idx);
            batch_specs.push(spec.as_str());
        }
    }

    if batch_specs.is_empty() {
        return Ok(results);
    }

    let batch_values = run_cat_file_batch(toplevel, &batch_specs)?;
    for (idx, value) in batch_indices.into_iter().zip(batch_values) {
        results[idx] = value;
    }
    Ok(results)
}

fn run_cat_file_batch(toplevel: &Path, specs: &[&str]) -> Result<Vec<Option<String>>, DiffError> {
    let mut child = Command::new("git")
        .current_dir(toplevel)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(["-c", "core.quotepath=false", "cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| DiffError::GitSpawn { source })?;

    let Some(mut stdin) = child.stdin.take() else {
        return Err(DiffError::GitFailed {
            args: "cat-file --batch".to_owned(),
            status: -1,
            stderr: "missing stdin pipe".to_owned(),
        });
    };
    let Some(stdout) = child.stdout.take() else {
        return Err(DiffError::GitFailed {
            args: "cat-file --batch".to_owned(),
            status: -1,
            stderr: "missing stdout pipe".to_owned(),
        });
    };
    let Some(mut stderr) = child.stderr.take() else {
        return Err(DiffError::GitFailed {
            args: "cat-file --batch".to_owned(),
            status: -1,
            stderr: "missing stderr pipe".to_owned(),
        });
    };

    let (parsed_res, stderr_bytes) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || -> std::io::Result<()> {
            for spec in specs {
                stdin.write_all(spec.as_bytes())?;
                stdin.write_all(b"\n")?;
            }
            stdin.flush()?;
            drop(stdin);
            Ok(())
        });

        let stderr_reader = scope.spawn(move || -> Vec<u8> {
            let mut buf = Vec::new();
            drop(stderr.read_to_end(&mut buf));
            buf
        });

        let mut reader = BufReader::new(stdout);
        let parsed = read_batch_responses(&mut reader, specs.len());
        let writer_res = writer.join();
        let stderr_buf = stderr_reader.join().unwrap_or_default();
        let final_parsed = match (parsed, writer_res) {
            (Ok(values), Ok(Ok(()))) => Ok(values),
            (Err(err), _) => Err(err),
            (_, Ok(Err(err))) => Err(err),
            (_, Err(_)) => Err(std::io::Error::other("git cat-file writer thread panicked")),
        };
        (final_parsed, stderr_buf)
    });

    let status = child
        .wait()
        .map_err(|source| DiffError::GitSpawn { source })?;
    if !status.success() {
        return Err(DiffError::GitFailed {
            args: "cat-file --batch".to_owned(),
            status: status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&stderr_bytes).trim().to_owned(),
        });
    }

    parsed_res.map_err(|source| DiffError::GitSpawn { source })
}

fn read_batch_responses<R: BufRead>(
    reader: &mut R,
    count: usize,
) -> std::io::Result<Vec<Option<String>>> {
    let mut out = Vec::with_capacity(count);
    let mut header = String::new();
    for _ in 0..count {
        header.clear();
        let read = reader.read_line(&mut header)?;
        if read == 0 {
            out.push(None);
            continue;
        }
        let line = header.trim_end_matches(['\r', '\n']);
        if line.ends_with(" missing") || line.ends_with(" ambiguous") {
            out.push(None);
            continue;
        }
        let mut parts = line.split(' ');
        let (_oid, Some(obj_type), Some(size_str), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            out.push(None);
            continue;
        };
        let Ok(size) = size_str.parse::<usize>() else {
            out.push(None);
            continue;
        };
        let mut buf = vec![0u8; size];
        reader.read_exact(&mut buf)?;
        let mut trailing = [0u8; 1];
        reader.read_exact(&mut trailing)?;
        if obj_type == "blob" {
            out.push(bytes_to_text(buf));
        } else {
            out.push(None);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let out = match Command::new("git")
            .current_dir(dir)
            .args(["-c", "core.autocrlf=false"])
            .args(args)
            .output()
        {
            Ok(o) => o,
            Err(err) => panic!("failed to run git {args:?}: {err}"),
        };
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn git_batch_show_text_reads_many_files_spaces_binary_and_missing() {
        let tmp = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let root = tmp.path();
        git(root, &["init"]);
        git(root, &["config", "user.name", "Test"]);
        git(root, &["config", "user.email", "test@example.com"]);
        git(root, &["config", "commit.gpgsign", "false"]);

        let mut specs = Vec::new();
        for i in 0..22 {
            let rel = format!("src/file {i}.txt");
            let path = root.join(&rel);
            if let Some(parent) = path.parent()
                && let Err(err) = std::fs::create_dir_all(parent)
            {
                panic!("mkdir failed: {err}");
            }
            if let Err(err) = std::fs::write(&path, format!("content-{i}\n")) {
                panic!("write failed: {err}");
            }
            specs.push(format!("HEAD:{rel}"));
        }
        let bin_path = root.join("src/data.bin");
        if let Err(err) = std::fs::write(&bin_path, [0u8, 1u8, 2u8, 0u8]) {
            panic!("write binary failed: {err}");
        }
        specs.push("HEAD:src/data.bin".to_owned());
        specs.push("HEAD:src/does-not-exist.txt".to_owned());

        git(root, &["add", "."]);
        git(root, &["commit", "-m", "initial"]);

        let results = match git_batch_show_text(root, &specs) {
            Ok(v) => v,
            Err(err) => panic!("git_batch_show_text failed: {err}"),
        };
        assert_eq!(results.len(), 24);
        for (i, item) in results.iter().take(22).enumerate() {
            assert_eq!(item.as_deref(), Some(format!("content-{i}\n").as_str()));
        }
        assert_eq!(results[22], None);
        assert_eq!(results[23], None);
    }
}
