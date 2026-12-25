#[path = "tests_helpers.rs"]
mod helpers;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use flate2::Compression;
use flate2::write::GzEncoder;
use fs2::FileExt;
use remand_core::config::{CustomArchiveKind, NpmClient, ToolsConfig};

use self::helpers::{
    FakeFetcher, FakeNpmRunner, SharedRunner, add_custom_binary_tool, build_chained_symlink_tar_gz,
    build_chained_symlink_zip, build_reverse_symlink_tar_gz, build_reverse_symlink_zip,
    build_tar_gz, build_tar_gz_with_raw_header, build_zip, config_with_cache, must, sha256_hex,
};
use super::{
    BinaryFetcher, SystemToolProvisioner, ToolError, ToolId, ToolProvisioner, UreqBinaryFetcher,
    extract_tar_gz_safe, extract_zip_safe, find_npm_bin_rel_for, resolve_cache_root_with_env,
    verify_sha256_hex,
};
use crate::process::CommandOutput;

#[test]
fn cache_root_precedence_prefers_env_then_config_then_home() {
    let cfg = ToolsConfig {
        cache_dir: "/from/config".to_owned(),
        ..ToolsConfig::default()
    };

    let from_env = resolve_cache_root_with_env(&cfg, |k| match k {
        "REMAND_TOOLS_DIR" => Some("/from/env".to_owned()),
        "HOME" => Some("/mock-home".to_owned()),
        _ => None,
    });
    assert_eq!(from_env, PathBuf::from("/from/env"));

    let from_cfg = resolve_cache_root_with_env(&cfg, |k| match k {
        "HOME" => Some("/mock-home".to_owned()),
        _ => None,
    });
    assert_eq!(from_cfg, PathBuf::from("/from/config"));

    let from_home = resolve_cache_root_with_env(&ToolsConfig::default(), |k| match k {
        "HOME" => Some("/mock-home".to_owned()),
        _ => None,
    });
    assert_eq!(from_home, PathBuf::from("/mock-home/.remand/tools"));
}

#[test]
fn binary_install_verifies_sha256_writes_ready_stamp_and_reuses_cache() {
    let tmp = must(tempfile::tempdir(), "tempdir");
    let archive = build_tar_gz(&[("mytool-1.0.0/mytool", b"#!/bin/sh\necho ok\n", 0o755)]);
    let digest = sha256_hex(&archive);
    let url = "https://example.invalid/mytool-1.0.0.tar.gz";

    let mut cfg = config_with_cache(tmp.path());
    add_custom_binary_tool(
        &mut cfg,
        "sql",
        "mytool",
        "1.0.0",
        url,
        &digest,
        CustomArchiveKind::TarGz,
    );

    let fetcher = Arc::new(FakeFetcher::new(vec![(url, archive)]));
    let prov = SystemToolProvisioner::with_fetcher(
        FakeNpmRunner::new(&[], vec![], None),
        Arc::clone(&fetcher) as Arc<dyn BinaryFetcher>,
    );

    let first = must(
        prov.resolve(&ToolId::Custom("sql".to_owned()), &cfg, false),
        "first resolve",
    );
    assert!(first.bin_path.is_file());
    assert!(first.root_dir.join(".ready.json").is_file());
    assert_eq!(first.provider, "binary");
    assert_eq!(first.version, "1.0.0");
    assert_eq!(fetcher.call_count(), 1);

    let second = must(
        prov.resolve(&ToolId::Custom("sql".to_owned()), &cfg, true),
        "second resolve offline",
    );
    assert_eq!(second.bin_path, first.bin_path);
    assert_eq!(fetcher.call_count(), 1);
}

#[test]
fn binary_install_rejects_tampered_sha256_and_leaves_cache_clean() {
    let tmp = must(tempfile::tempdir(), "tempdir");
    let real_archive = build_tar_gz(&[("mytool", b"good", 0o755)]);
    let tampered = build_tar_gz(&[("mytool", b"evil", 0o755)]);
    let expected = sha256_hex(&real_archive);
    let url = "https://example.invalid/mytool.tar.gz";

    assert!(matches!(
        verify_sha256_hex(&tampered, &expected, "mytool"),
        Err(ToolError::ChecksumMismatch { .. })
    ));

    let mut cfg = config_with_cache(tmp.path());
    add_custom_binary_tool(
        &mut cfg,
        "sql",
        "mytool",
        "1.0.0",
        url,
        &expected,
        CustomArchiveKind::TarGz,
    );
    let fetcher = Arc::new(FakeFetcher::new(vec![(url, tampered)]));
    let prov = SystemToolProvisioner::with_fetcher(
        FakeNpmRunner::new(&[], vec![], None),
        fetcher as Arc<dyn BinaryFetcher>,
    );

    let err = prov.resolve(&ToolId::Custom("sql".to_owned()), &cfg, false);
    assert!(matches!(err, Err(ToolError::ChecksumMismatch { .. })));

    let tool_dir = tmp.path().join("binary").join("sql");
    if tool_dir.exists() {
        let remaining: Vec<_> = must(std::fs::read_dir(&tool_dir), "read_dir")
            .flatten()
            .filter(|e| e.path().is_dir())
            .collect();
        assert!(
            remaining.is_empty(),
            "expected no leftover slot/staging dirs: {remaining:?}"
        );
    }
}

#[test]
fn extract_tar_gz_and_zip_reject_path_traversal_entries() {
    let tmp = must(tempfile::tempdir(), "tempdir");
    let dest = tmp.path().join("stage");
    must(std::fs::create_dir_all(&dest), "create stage");

    for bad_path in ["../escape.txt", "/abs/path.txt"] {
        let tgz = build_tar_gz_with_raw_header(bad_path, b"bad");
        assert!(
            matches!(
                extract_tar_gz_safe(&tgz, &dest, "test-tar"),
                Err(ToolError::UnsafeArchivePath { .. })
            ),
            "tar.gz must reject {bad_path}"
        );

        let zip_bytes = build_zip(&[(bad_path, b"bad")]);
        assert!(
            matches!(
                extract_zip_safe(&zip_bytes, &dest, "test-zip"),
                Err(ToolError::UnsafeArchivePath { .. })
            ),
            "zip must reject {bad_path}"
        );
    }

    assert!(!tmp.path().join("escape.txt").exists());
}

#[test]
fn extract_tar_gz_rejects_escaping_symlink_and_windows_backslash_traversal() {
    let tmp = must(tempfile::tempdir(), "tempdir");
    let dest = tmp.path().join("stage");
    must(std::fs::create_dir_all(&dest), "create stage");

    let backslash_zip = build_zip(&[("..\\escape.txt", b"bad")]);
    assert!(matches!(
        extract_zip_safe(&backslash_zip, &dest, "test-zip"),
        Err(ToolError::UnsafeArchivePath { .. })
    ));

    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    {
        let mut builder = tar::Builder::new(&mut gz);
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        header.set_mode(0o777);
        must(
            builder.append_link(&mut header, "sub/link", "../../outside"),
            "append symlink",
        );
        must(builder.finish(), "finish tar");
    }
    let sym_tgz = must(gz.finish(), "finish gz");
    assert!(matches!(
        extract_tar_gz_safe(&sym_tgz, &dest, "test-tar"),
        Err(ToolError::UnsafeArchivePath { .. })
    ));
}

#[test]
fn extract_tar_gz_and_zip_reject_chained_symlink_escape_without_creating_outside_dirs() {
    let tmp = must(tempfile::tempdir(), "tempdir");
    let tar_dest = tmp.path().join("tar-stage");
    must(std::fs::create_dir_all(&tar_dest), "create tar stage");
    assert!(matches!(
        extract_tar_gz_safe(&build_chained_symlink_tar_gz(), &tar_dest, "test-tar"),
        Err(ToolError::UnsafeArchivePath { .. })
    ));
    assert!(!tmp.path().join("escape").exists());
    assert!(!tar_dest.join("c").exists());

    let zip_dest = tmp.path().join("zip-stage");
    must(std::fs::create_dir_all(&zip_dest), "create zip stage");
    assert!(matches!(
        extract_zip_safe(&build_chained_symlink_zip(), &zip_dest, "test-zip"),
        Err(ToolError::UnsafeArchivePath { .. })
    ));
    assert!(!tmp.path().join("escape").exists());
    assert!(!zip_dest.join("c").exists());

    let rev_tar = tmp.path().join("rev-tar");
    let rev_zip = tmp.path().join("rev-zip");
    assert!(matches!(
        extract_tar_gz_safe(&build_reverse_symlink_tar_gz(), &rev_tar, "test-tar"),
        Err(ToolError::UnsafeArchivePath { .. })
    ));
    assert!(matches!(
        extract_zip_safe(&build_reverse_symlink_zip(), &rev_zip, "test-zip"),
        Err(ToolError::UnsafeArchivePath { .. })
    ));
    assert!(!rev_tar.join("escape").exists());
    assert!(!rev_zip.join("escape").exists());
}

#[test]
fn find_npm_bin_rel_prefers_exe_then_cmd_on_windows_and_skips_posix_shim() {
    let tmp = must(tempfile::tempdir(), "tempdir");
    let bin_dir = tmp.path().join("node_modules").join(".bin");
    must(std::fs::create_dir_all(&bin_dir), "create .bin");
    must(
        std::fs::write(bin_dir.join("oxlint"), "#!/bin/sh\n"),
        "shim",
    );
    assert_eq!(find_npm_bin_rel_for(true, tmp.path(), "oxlint"), None);
    assert_eq!(
        find_npm_bin_rel_for(false, tmp.path(), "oxlint").as_deref(),
        Some("node_modules/.bin/oxlint")
    );
    must(
        std::fs::write(bin_dir.join("oxlint.cmd"), "@echo off\n"),
        "cmd",
    );
    assert_eq!(
        find_npm_bin_rel_for(true, tmp.path(), "oxlint").as_deref(),
        Some("node_modules/.bin/oxlint.cmd")
    );
    must(std::fs::write(bin_dir.join("oxlint.exe"), "MZ"), "exe");
    assert_eq!(
        find_npm_bin_rel_for(true, tmp.path(), "oxlint").as_deref(),
        Some("node_modules/.bin/oxlint.exe")
    );
}

#[test]
fn concurrent_provision_serializes_via_advisory_lockfile() {
    let tmp = must(tempfile::tempdir(), "tempdir");
    let archive = build_tar_gz(&[("mytool", b"binary-content", 0o755)]);
    let digest = sha256_hex(&archive);
    let url = "https://example.invalid/mytool-lock.tar.gz";

    let mut cfg = config_with_cache(tmp.path());
    add_custom_binary_tool(
        &mut cfg,
        "sql",
        "mytool",
        "1.0.0",
        url,
        &digest,
        CustomArchiveKind::TarGz,
    );

    let fetcher =
        Arc::new(FakeFetcher::new(vec![(url, archive)]).with_delay(Duration::from_millis(80)));
    let prov = Arc::new(SystemToolProvisioner::with_fetcher(
        FakeNpmRunner::new(&[], vec![], None),
        Arc::clone(&fetcher) as Arc<dyn BinaryFetcher>,
    ));

    let id = ToolId::Custom("sql".to_owned());
    let (r1, r2) = std::thread::scope(|s| {
        let p1 = Arc::clone(&prov);
        let p2 = Arc::clone(&prov);
        let c1 = &cfg;
        let c2 = &cfg;
        let i1 = &id;
        let i2 = &id;
        let h1 = s.spawn(move || p1.resolve(i1, c1, false));
        let h2 = s.spawn(move || p2.resolve(i2, c2, false));
        (
            must(h1.join().map_err(|_| "thread 1 panic"), "join 1"),
            must(h2.join().map_err(|_| "thread 2 panic"), "join 2"),
        )
    });

    let res1 = must(r1, "thread 1 resolve");
    let res2 = must(r2, "thread 2 resolve");
    assert_eq!(res1.bin_path, res2.bin_path);
    assert_eq!(fetcher.call_count(), 1);
}

#[test]
fn offline_or_auto_install_false_returns_offline_error_for_uncached_tool() {
    let tmp = must(tempfile::tempdir(), "tempdir");
    let archive = build_tar_gz(&[("mytool", b"bin", 0o755)]);
    let digest = sha256_hex(&archive);
    let url = "https://example.invalid/mytool-offline.tar.gz";

    let mut cfg = config_with_cache(tmp.path());
    add_custom_binary_tool(
        &mut cfg,
        "sql",
        "mytool",
        "1.0.0",
        url,
        &digest,
        CustomArchiveKind::TarGz,
    );

    let fetcher = Arc::new(FakeFetcher::new(vec![(url, archive)]));
    let prov = SystemToolProvisioner::with_fetcher(
        FakeNpmRunner::new(&[], vec![], None),
        Arc::clone(&fetcher) as Arc<dyn BinaryFetcher>,
    );

    assert!(matches!(
        prov.resolve(&ToolId::Custom("sql".to_owned()), &cfg, true),
        Err(ToolError::OfflineOrDisabled { .. })
    ));

    cfg.tools.auto_install = false;
    assert!(matches!(
        prov.resolve(&ToolId::Custom("sql".to_owned()), &cfg, false),
        Err(ToolError::OfflineOrDisabled { .. })
    ));
    assert_eq!(fetcher.call_count(), 0);
}

#[test]
fn npm_provider_runs_ignore_scripts_checks_node_version_and_resolves_bin() {
    let tmp = must(tempfile::tempdir(), "tempdir");
    let mut cfg = config_with_cache(tmp.path());
    cfg.tools.npm_client = NpmClient::Auto;

    let old_node = FakeNpmRunner::new(
        &["node", "npm"],
        vec![Ok(CommandOutput {
            status: 0,
            stdout: "v20.11.0\n".to_owned(),
            stderr: String::new(),
        })],
        Some("oxlint"),
    );
    let old_prov = SystemToolProvisioner::with_fetcher(
        old_node,
        Arc::new(FakeFetcher::new(vec![])) as Arc<dyn BinaryFetcher>,
    );
    assert!(matches!(
        old_prov.resolve(&ToolId::Oxc { type_aware: true }, &cfg, false),
        Err(ToolError::MissingRuntime { .. })
    ));

    let ok_runner = Arc::new(FakeNpmRunner::new(
        &["node", "npm"],
        vec![
            Ok(CommandOutput {
                status: 0,
                stdout: "v22.18.0\n".to_owned(),
                stderr: String::new(),
            }),
            Ok(CommandOutput {
                status: 0,
                stdout: String::new(),
                stderr: String::new(),
            }),
        ],
        Some("oxlint"),
    ));
    let ok_prov = SystemToolProvisioner::with_fetcher(
        SharedRunner(Arc::clone(&ok_runner)),
        Arc::new(FakeFetcher::new(vec![])) as Arc<dyn BinaryFetcher>,
    );

    let res = must(
        ok_prov.resolve(&ToolId::Oxc { type_aware: true }, &cfg, false),
        "oxc resolve",
    );
    assert_eq!(res.provider, "npm");
    assert!(
        res.bin_path
            .ends_with(Path::new("node_modules/.bin/oxlint"))
    );
    assert!(res.bin_path.is_file());

    let calls = ok_runner.recorded_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].args, vec!["--version"]);
    assert_eq!(
        calls[1].args,
        vec!["ci", "--ignore-scripts", "--no-audit", "--no-fund"]
    );
}

#[test]
fn tools_clean_removes_only_unreferenced_cached_versions() {
    let tmp = must(tempfile::tempdir(), "tempdir");
    let archive = build_tar_gz(&[("mytool", b"bin", 0o755)]);
    let digest = sha256_hex(&archive);
    let url = "https://example.invalid/mytool-clean.tar.gz";

    let mut cfg = config_with_cache(tmp.path());
    add_custom_binary_tool(
        &mut cfg,
        "sql",
        "mytool",
        "1.0.0",
        url,
        &digest,
        CustomArchiveKind::TarGz,
    );

    let prov = SystemToolProvisioner::with_fetcher(
        FakeNpmRunner::new(&[], vec![], None),
        Arc::new(FakeFetcher::new(vec![(url, archive)])) as Arc<dyn BinaryFetcher>,
    );

    let active = must(
        prov.resolve(&ToolId::Custom("sql".to_owned()), &cfg, false),
        "resolve active",
    );
    let stale_slot = tmp.path().join("binary").join("sql").join("0.9.0-old");
    must(std::fs::create_dir_all(&stale_slot), "create stale slot");
    must(
        std::fs::write(stale_slot.join(".ready.json"), "{}"),
        "write stale ready",
    );
    let orphan_tool_slot = tmp.path().join("binary").join("obsolete").join("1.0.0");
    must(
        std::fs::create_dir_all(&orphan_tool_slot),
        "create orphan slot",
    );
    let staging_dir = tmp.path().join("binary").join("sql").join(".staging-live");
    must(std::fs::create_dir_all(&staging_dir), "create staging dir");
    let locked_slot = tmp.path().join("binary").join("sql").join("1.1.0-locked");
    must(std::fs::create_dir_all(&locked_slot), "create locked slot");
    let lock_path = tmp
        .path()
        .join("binary")
        .join("sql")
        .join("1.1.0-locked.lock");
    let lock_file = must(
        std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path),
        "open lock",
    );
    must(lock_file.lock_exclusive(), "acquire exclusive lock");

    let removed = must(prov.clean(&cfg), "clean");
    assert_eq!(removed, 2);
    assert!(active.root_dir.exists());
    assert!(!stale_slot.exists());
    assert!(!orphan_tool_slot.exists());
    assert!(staging_dir.exists());
    assert!(locked_slot.exists());
    assert!(lock_path.exists());
    drop(lock_file);
}

#[test]
fn ureq_binary_fetcher_builds_agent_with_ring_provider() {
    let agent = UreqBinaryFetcher.build_agent();
    let tls = agent.config().tls_config();
    assert_eq!(tls.provider(), ureq::tls::TlsProvider::Rustls);
    assert!(matches!(tls.root_certs(), ureq::tls::RootCerts::WebPki));
    assert!(!tls.disable_verification());
    let opt = tls.unversioned_rustls_crypto_provider().as_ref();
    let provider = must(opt.ok_or("no provider"), "ring provider");
    assert_eq!(
        provider.cipher_suites,
        rustls::crypto::ring::DEFAULT_CIPHER_SUITES
    );
    let cfg = rustls::ClientConfig::builder_with_provider(Arc::clone(provider));
    assert!(cfg.with_safe_default_protocol_versions().is_ok());
}
