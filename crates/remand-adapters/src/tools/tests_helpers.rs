use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flate2::Compression;
use flate2::write::GzEncoder;
use remand_core::config::{
    CustomArchiveKind, CustomLanguageConfig, CustomToolConfig, CustomToolProvider, RemandConfig,
};
use sha2::{Digest, Sha256};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::{BinaryFetcher, ToolError};
use crate::process::{CommandOutput, CommandRunner, CommandSpec, ProcessError};

pub fn must<T, E: std::fmt::Display>(res: Result<T, E>, ctx: &str) -> T {
    match res {
        Ok(v) => v,
        Err(err) => panic!("{ctx}: {err}"),
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn build_tar_gz(entries: &[(&str, &[u8], u32)]) -> Vec<u8> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    {
        let mut builder = tar::Builder::new(&mut gz);
        for (path, body, mode) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(*mode);
            header.set_cksum();
            must(
                builder.append_data(&mut header, path, *body),
                "append tar entry",
            );
        }
        must(builder.finish(), "finish tar");
    }
    must(gz.finish(), "finish gzip")
}

pub fn build_tar_gz_with_raw_header(raw_path: &str, body: &[u8]) -> Vec<u8> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    {
        let mut header = [0u8; 512];
        let name_bytes = raw_path.as_bytes();
        header[..name_bytes.len()].copy_from_slice(name_bytes);
        header[100..108].copy_from_slice(b"0000755\0");
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        let size_oct = format!("{:011o}\0", body.len());
        header[124..136].copy_from_slice(size_oct.as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let chksum: u32 = header.iter().map(|b| u32::from(*b)).sum();
        let chksum_str = format!("{chksum:06o}\0 ");
        header[148..156].copy_from_slice(chksum_str.as_bytes());
        must(gz.write_all(&header), "write tar header");
        must(gz.write_all(body), "write tar body");
        let pad = (512 - (body.len() % 512)) % 512;
        if pad > 0 {
            must(gz.write_all(&vec![0u8; pad]), "write tar pad");
        }
        must(gz.write_all(&[0u8; 1024]), "write tar eof");
    }
    must(gz.finish(), "finish gzip")
}

pub fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().unix_permissions(0o755);
        for (name, body) in entries {
            must(writer.start_file(*name, opts), "start zip entry");
            must(writer.write_all(body), "write zip entry");
        }
        must(writer.finish(), "finish zip");
    }
    cursor.into_inner()
}

pub fn build_chained_symlink_tar_gz() -> Vec<u8> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    {
        let mut builder = tar::Builder::new(&mut gz);
        let mut link1 = tar::Header::new_gnu();
        link1.set_entry_type(tar::EntryType::Symlink);
        link1.set_size(0);
        link1.set_mode(0o777);
        must(builder.append_link(&mut link1, "a/b", ".."), "append link1");
        let mut link2 = tar::Header::new_gnu();
        link2.set_entry_type(tar::EntryType::Symlink);
        link2.set_size(0);
        link2.set_mode(0o777);
        must(
            builder.append_link(&mut link2, "a/b/c", "../escape"),
            "append link2",
        );
        let mut file_hdr = tar::Header::new_gnu();
        file_hdr.set_size(3);
        file_hdr.set_mode(0o644);
        file_hdr.set_cksum();
        must(
            builder.append_data(&mut file_hdr, "a/b/c/sub/file", &b"bad"[..]),
            "append file",
        );
        must(builder.finish(), "finish tar");
    }
    must(gz.finish(), "finish gz")
}

pub fn build_chained_symlink_zip() -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);
        must(
            writer.add_symlink("a/b", "..", SimpleFileOptions::default()),
            "add zip link1",
        );
        must(
            writer.add_symlink("a/b/c", "../escape", SimpleFileOptions::default()),
            "add zip link2",
        );
        let file_opts = SimpleFileOptions::default().unix_permissions(0o644);
        must(
            writer.start_file("a/b/c/sub/file", file_opts),
            "start zip file",
        );
        must(writer.write_all(b"bad"), "write file");
        must(writer.finish(), "finish zip");
    }
    cursor.into_inner()
}

pub fn build_reverse_symlink_tar_gz() -> Vec<u8> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    {
        let mut builder = tar::Builder::new(&mut gz);
        let mut link1 = tar::Header::new_gnu();
        link1.set_entry_type(tar::EntryType::Symlink);
        link1.set_size(0);
        link1.set_mode(0o777);
        must(
            builder.append_link(&mut link1, "escape", "c/d/.."),
            "append link1",
        );
        let mut link2 = tar::Header::new_gnu();
        link2.set_entry_type(tar::EntryType::Symlink);
        link2.set_size(0);
        link2.set_mode(0o777);
        must(builder.append_link(&mut link2, "c/d", ".."), "append link2");
        must(builder.finish(), "finish tar");
    }
    must(gz.finish(), "finish gz")
}

pub fn build_reverse_symlink_zip() -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);
        must(
            writer.add_symlink("escape", "c/d/..", SimpleFileOptions::default()),
            "add zip link1",
        );
        must(
            writer.add_symlink("c/d", "..", SimpleFileOptions::default()),
            "add zip link2",
        );
        must(writer.finish(), "finish zip");
    }
    cursor.into_inner()
}

pub struct FakeFetcher {
    payloads: Mutex<BTreeMap<String, Vec<u8>>>,
    calls: Arc<AtomicUsize>,
    delay: Duration,
}

impl FakeFetcher {
    pub fn new(entries: Vec<(&str, Vec<u8>)>) -> Self {
        Self {
            payloads: Mutex::new(
                entries
                    .into_iter()
                    .map(|(k, v)| (k.to_owned(), v))
                    .collect(),
            ),
            calls: Arc::new(AtomicUsize::new(0)),
            delay: Duration::ZERO,
        }
    }

    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl BinaryFetcher for FakeFetcher {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, ToolError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if !self.delay.is_zero() {
            std::thread::sleep(self.delay);
        }
        let guard = must(self.payloads.lock(), "payloads lock");
        guard
            .get(url)
            .cloned()
            .ok_or_else(|| ToolError::InstallFailed {
                tool: "fake-fetcher".to_owned(),
                detail: format!("unexpected url: {url}"),
            })
    }
}

pub struct FakeNpmRunner {
    existing: Vec<String>,
    responses: Mutex<VecDeque<Result<CommandOutput, ProcessError>>>,
    calls: Mutex<Vec<CommandSpec>>,
    create_bin_on_install: Option<String>,
}

impl FakeNpmRunner {
    pub fn new(
        existing: &[&str],
        responses: Vec<Result<CommandOutput, ProcessError>>,
        create_bin_on_install: Option<&str>,
    ) -> Self {
        Self {
            existing: existing.iter().map(|s| (*s).to_owned()).collect(),
            responses: Mutex::new(VecDeque::from(responses)),
            calls: Mutex::new(Vec::new()),
            create_bin_on_install: create_bin_on_install.map(str::to_owned),
        }
    }

    pub fn recorded_calls(&self) -> Vec<CommandSpec> {
        must(self.calls.lock(), "calls lock").clone()
    }
}

impl CommandRunner for FakeNpmRunner {
    fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, ProcessError> {
        must(self.calls.lock(), "calls lock").push(spec.clone());
        let out = must(self.responses.lock(), "responses lock")
            .pop_front()
            .unwrap_or_else(|| {
                Err(ProcessError::NotFound {
                    program: spec.program.display().to_string(),
                })
            })?;
        if out.status == 0
            && let Some(bin) = &self.create_bin_on_install
            && spec.args.iter().any(|a| a == "ci" || a == "install")
        {
            let bin_path = spec.cwd.join("node_modules").join(".bin").join(bin);
            if let Some(parent) = bin_path.parent() {
                must(std::fs::create_dir_all(parent), "create .bin dir");
            }
            must(std::fs::write(&bin_path, "#!/bin/sh\n"), "write fake bin");
        }
        Ok(out)
    }

    fn exists(&self, program: &Path, _cwd: &Path) -> bool {
        let name = program.file_name().and_then(|n| n.to_str()).unwrap_or("");
        self.existing.iter().any(|e| e == name)
    }
}

pub struct SharedRunner<R>(pub Arc<R>);

impl<R: CommandRunner> CommandRunner for SharedRunner<R> {
    fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, ProcessError> {
        self.0.run(spec)
    }

    fn exists(&self, program: &Path, cwd: &Path) -> bool {
        self.0.exists(program, cwd)
    }
}

pub fn config_with_cache(cache_dir: &Path) -> RemandConfig {
    let mut cfg = RemandConfig::default();
    cfg.tools.cache_dir = cache_dir.display().to_string();
    cfg
}

pub fn add_custom_binary_tool(
    cfg: &mut RemandConfig,
    lang: &str,
    bin: &str,
    version: &str,
    url: &str,
    sha256: &str,
    archive: CustomArchiveKind,
) {
    cfg.languages.custom.insert(
        lang.to_owned(),
        CustomLanguageConfig {
            extensions: vec![format!(".{lang}")],
            tool: Some(CustomToolConfig {
                provider: CustomToolProvider::Binary,
                bin: bin.to_owned(),
                version: Some(version.to_owned()),
                url: Some(url.to_owned()),
                sha256: Some(sha256.to_owned()),
                archive: Some(archive),
                packages: BTreeMap::new(),
            }),
            ..CustomLanguageConfig::default()
        },
    );
}
