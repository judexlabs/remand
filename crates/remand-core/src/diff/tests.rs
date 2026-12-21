use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use super::parse::parse_unified_diff_hunks;
use super::{
    ChangedFile, DiffOptions, DiffSnapshot, FileChangeKind, collect_diff, compute_tree_hash,
};

fn run_git(repo_root: &Path, args: &[&str]) {
    let output = match Command::new("git")
        .current_dir(repo_root)
        .args(["-c", "core.autocrlf=false"])
        .args(args)
        .output()
    {
        Ok(out) => out,
        Err(err) => panic!("failed to run git {args:?}: {err}"),
    };
    if !output.status.success() {
        panic!(
            "git {args:?} failed ({}):\nstdout: {}\nstderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

fn init_repo() -> tempfile::TempDir {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("failed to create tempdir: {err}"),
    };
    run_git(dir.path(), &["init"]);
    run_git(dir.path(), &["config", "user.name", "Remand Test"]);
    run_git(
        dir.path(),
        &["config", "user.email", "remand-test@example.com"],
    );
    run_git(dir.path(), &["config", "commit.gpgsign", "false"]);
    dir
}

fn write_file(repo_root: &Path, rel_path: &str, contents: &str) {
    let path = repo_root.join(rel_path);
    if let Some(parent) = path.parent()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        panic!("failed to create parent dirs for {rel_path}: {err}");
    }
    if let Err(err) = std::fs::write(&path, contents) {
        panic!("failed to write {rel_path}: {err}");
    }
}

fn lines(nums: &[usize]) -> BTreeSet<usize> {
    nums.iter().copied().collect()
}

fn find_file<'a>(snapshot: &'a DiffSnapshot, path: &str) -> &'a ChangedFile {
    match snapshot.files.iter().find(|f| f.path == path) {
        Some(file) => file,
        None => panic!("expected `{path}` in {:?}", snapshot.files),
    }
}

#[test]
fn collect_diff_handles_unborn_head_without_crashing() {
    let dir = init_repo();
    let src = "export const a = 1;\nexport const b = 2;\nexport const c = 3;\n";
    write_file(dir.path(), "src/index.ts", src);

    let snapshot = match collect_diff(
        dir.path(),
        &DiffOptions {
            base: "HEAD".to_owned(),
            staged_only: false,
        },
    ) {
        Ok(s) => s,
        Err(err) => panic!("collect_diff failed on unborn HEAD: {err}"),
    };

    assert!(!snapshot.has_head);
    assert_eq!(snapshot.base_ref, None);
    assert_eq!(snapshot.repo_root, dir.path());
    assert_eq!(snapshot.files.len(), 1);

    let file = find_file(&snapshot, "src/index.ts");
    assert_eq!(file.kind, FileChangeKind::Untracked);
    assert_eq!(file.added_lines, lines(&[1, 2, 3]));
    assert!(file.removed_lines.is_empty());
    assert_eq!(file.base_content, None);
    assert_eq!(file.current_content.as_deref(), Some(src));
}

#[test]
fn collect_diff_captures_added_line_numbers_base_content_and_untracked_files() {
    let dir = init_repo();
    let a_base = "line1\nline2\nline3\nline4\n";
    let c_base = "remove me\nsecond line\n";
    write_file(dir.path(), "a.ts", a_base);
    write_file(dir.path(), "c.ts", c_base);
    run_git(dir.path(), &["add", "."]);
    run_git(dir.path(), &["commit", "-m", "initial"]);

    let a_curr = "line1\nline2_mod\nline3\nline4_mod\n";
    let b_curr = "export const b = true;\n";
    write_file(dir.path(), "a.ts", a_curr);
    write_file(dir.path(), "b.ts", b_curr);
    if let Err(err) = std::fs::remove_file(dir.path().join("c.ts")) {
        panic!("failed to remove c.ts: {err}");
    }

    let snapshot = match collect_diff(
        dir.path(),
        &DiffOptions {
            base: "HEAD".to_owned(),
            staged_only: false,
        },
    ) {
        Ok(s) => s,
        Err(err) => panic!("collect_diff failed: {err}"),
    };

    assert!(snapshot.has_head);
    assert_eq!(snapshot.base_ref.as_deref(), Some("HEAD"));
    assert_eq!(snapshot.files.len(), 3);

    let a = find_file(&snapshot, "a.ts");
    assert_eq!(a.kind, FileChangeKind::Modified);
    assert_eq!(a.added_lines, lines(&[2, 4]));
    assert_eq!(a.removed_lines, lines(&[2, 4]));
    assert_eq!(a.base_content.as_deref(), Some(a_base));
    assert_eq!(a.current_content.as_deref(), Some(a_curr));

    let b = find_file(&snapshot, "b.ts");
    assert_eq!(b.kind, FileChangeKind::Untracked);
    assert_eq!(b.added_lines, lines(&[1]));
    assert!(b.removed_lines.is_empty());
    assert_eq!(b.base_content, None);
    assert_eq!(b.current_content.as_deref(), Some(b_curr));

    let c = find_file(&snapshot, "c.ts");
    assert_eq!(c.kind, FileChangeKind::Deleted);
    assert!(c.added_lines.is_empty());
    assert_eq!(c.removed_lines, lines(&[1, 2]));
    assert_eq!(c.base_content.as_deref(), Some(c_base));
    assert_eq!(c.current_content, None);
}

#[test]
fn collect_diff_staged_only_ignores_unstaged_edits() {
    let dir = init_repo();
    let base = "one\ntwo\nthree\nfour\n";
    write_file(dir.path(), "app.ts", base);
    run_git(dir.path(), &["add", "."]);
    run_git(dir.path(), &["commit", "-m", "initial"]);

    let staged = "one\ntwo_staged\nthree\nfour\n";
    write_file(dir.path(), "app.ts", staged);
    run_git(dir.path(), &["add", "app.ts"]);

    let unstaged = "one\ntwo_staged\nthree\nfour_unstaged\n";
    write_file(dir.path(), "app.ts", unstaged);
    write_file(dir.path(), "untracked.ts", "export const u = 1;\n");

    let snapshot = match collect_diff(
        dir.path(),
        &DiffOptions {
            base: "HEAD".to_owned(),
            staged_only: true,
        },
    ) {
        Ok(s) => s,
        Err(err) => panic!("collect_diff staged_only failed: {err}"),
    };

    assert!(snapshot.has_head);
    assert_eq!(snapshot.base_ref.as_deref(), Some("HEAD"));
    assert_eq!(snapshot.files.len(), 1);

    let app = find_file(&snapshot, "app.ts");
    assert_eq!(app.kind, FileChangeKind::Modified);
    assert_eq!(app.added_lines, lines(&[2]));
    assert_eq!(app.removed_lines, lines(&[2]));
    assert_eq!(app.base_content.as_deref(), Some(base));
    assert_eq!(app.current_content.as_deref(), Some(staged));
}

#[test]
fn collect_diff_handles_renames_and_unborn_staged_files() {
    let unborn = init_repo();
    let staged_new = "export const first = 1;\n";
    write_file(unborn.path(), "new.ts", staged_new);
    run_git(unborn.path(), &["add", "new.ts"]);
    write_file(
        unborn.path(),
        "new.ts",
        "export const first = 1;\nexport const unstaged = 2;\n",
    );
    write_file(unborn.path(), "ignored.ts", "export const x = 0;\n");

    let unborn_staged = match collect_diff(
        unborn.path(),
        &DiffOptions {
            base: "HEAD".to_owned(),
            staged_only: true,
        },
    ) {
        Ok(s) => s,
        Err(err) => panic!("unborn staged diff failed: {err}"),
    };
    assert!(!unborn_staged.has_head);
    assert_eq!(unborn_staged.base_ref, None);
    assert_eq!(unborn_staged.files.len(), 1);
    let new_file = find_file(&unborn_staged, "new.ts");
    assert_eq!(new_file.kind, FileChangeKind::Added);
    assert_eq!(new_file.added_lines, lines(&[1]));
    assert_eq!(new_file.base_content, None);
    assert_eq!(new_file.current_content.as_deref(), Some(staged_new));

    let repo = init_repo();
    let orig = "a\nb\nc\nd\ne\n";
    write_file(repo.path(), "old.ts", orig);
    run_git(repo.path(), &["add", "."]);
    run_git(repo.path(), &["commit", "-m", "initial"]);

    run_git(repo.path(), &["mv", "old.ts", "renamed.ts"]);
    let updated = "a\nb\nc\nd\ne_mod\n";
    write_file(repo.path(), "renamed.ts", updated);

    let renamed_snapshot = match collect_diff(
        repo.path(),
        &DiffOptions {
            base: "HEAD".to_owned(),
            staged_only: false,
        },
    ) {
        Ok(s) => s,
        Err(err) => panic!("rename diff failed: {err}"),
    };
    assert_eq!(renamed_snapshot.files.len(), 1);
    let renamed = find_file(&renamed_snapshot, "renamed.ts");
    assert_eq!(
        renamed.kind,
        FileChangeKind::Renamed {
            from: "old.ts".to_owned()
        }
    );
    assert_eq!(renamed.added_lines, lines(&[5]));
    assert_eq!(renamed.removed_lines, lines(&[5]));
    assert_eq!(renamed.base_content.as_deref(), Some(orig));
    assert_eq!(renamed.current_content.as_deref(), Some(updated));
}

#[test]
fn collect_diff_handles_header_like_lines_inside_hunks() {
    let dir = init_repo();
    write_file(dir.path(), "patch_test.txt", "before\n");
    run_git(dir.path(), &["add", "."]);
    run_git(dir.path(), &["commit", "-m", "initial"]);

    let tricky = "before\ndiff --git a/fake b/fake\n--- a/fake\n+++ b/fake\n@@ -1 +1 @@\n";
    write_file(dir.path(), "patch_test.txt", tricky);

    let snapshot = match collect_diff(
        dir.path(),
        &DiffOptions {
            base: "HEAD".to_owned(),
            staged_only: false,
        },
    ) {
        Ok(s) => s,
        Err(err) => panic!("diff with header-like content failed: {err}"),
    };

    assert_eq!(snapshot.files.len(), 1);
    let file = find_file(&snapshot, "patch_test.txt");
    assert_eq!(file.kind, FileChangeKind::Modified);
    assert_eq!(file.added_lines, lines(&[2, 3, 4, 5]));
    assert!(file.removed_lines.is_empty());
}

#[test]
fn collect_diff_ignores_inter_hunk_context_config_and_parser_handles_context_lines() {
    let dir = init_repo();
    run_git(dir.path(), &["config", "diff.interHunkContext", "3"]);
    write_file(dir.path(), "a.ts", "l1\nl2\nl3\nl4\nl5\n");
    write_file(dir.path(), "z.ts", "z1\nz2\n");
    run_git(dir.path(), &["add", "."]);
    run_git(dir.path(), &["commit", "-m", "initial"]);

    write_file(dir.path(), "a.ts", "l1_mod\nl2\nl3\nl4_mod\nl5\n");
    write_file(dir.path(), "z.ts", "z1\nz2_mod\n");

    let snapshot = match collect_diff(
        dir.path(),
        &DiffOptions {
            base: "HEAD".to_owned(),
            staged_only: false,
        },
    ) {
        Ok(s) => s,
        Err(err) => panic!("collect_diff with interHunkContext failed: {err}"),
    };

    assert_eq!(snapshot.files.len(), 2);
    let a = find_file(&snapshot, "a.ts");
    assert_eq!(a.added_lines, lines(&[1, 4]));
    assert_eq!(a.removed_lines, lines(&[1, 4]));
    let z = find_file(&snapshot, "z.ts");
    assert_eq!(z.added_lines, lines(&[2]));
    assert_eq!(z.removed_lines, lines(&[2]));

    let synthetic_patch = "\
diff --git a/a.ts b/a.ts
--- a/a.ts
+++ b/a.ts
@@ -1,3 +1,3 @@
-old1
+new1
 ctx
-old3
+new3
@@ -10,1 +10,1 @@
-old10
+new10
diff --git a/z.ts b/z.ts
--- a/z.ts
+++ b/z.ts
@@ -2,1 +2,1 @@
-z_old
+z_new
";
    let known: BTreeSet<String> = ["a.ts", "z.ts"].into_iter().map(str::to_owned).collect();
    let parsed = parse_unified_diff_hunks(synthetic_patch, &known);
    assert_eq!(
        parsed.get("a.ts"),
        Some(&(lines(&[1, 2, 3, 10]), lines(&[1, 2, 3, 10])))
    );
    assert_eq!(parsed.get("z.ts"), Some(&(lines(&[2]), lines(&[2]))));
}

#[test]
fn compute_tree_hash_excludes_docs_and_remand_dir_but_changes_on_code_edit() {
    let dir = init_repo();
    write_file(dir.path(), "src/app.ts", "export const v = 1;\n");
    write_file(dir.path(), "README.md", "# Initial\n");
    write_file(dir.path(), "docs/guide.txt", "v1 docs\n");
    write_file(dir.path(), ".remand/receipt.json", "{\"ok\":true}\n");
    run_git(dir.path(), &["add", "."]);
    run_git(dir.path(), &["commit", "-m", "initial"]);

    let initial = match compute_tree_hash(dir.path(), &[], true) {
        Ok(h) => h,
        Err(err) => panic!("initial hash failed: {err}"),
    };
    assert_eq!(initial.len(), 64);

    write_file(dir.path(), "README.md", "# Changed\n");
    write_file(dir.path(), "docs/guide.txt", "v2 docs\n");
    write_file(dir.path(), ".remand/receipt.json", "{\"ok\":false}\n");
    let after_docs_and_remand = match compute_tree_hash(dir.path(), &[], true) {
        Ok(h) => h,
        Err(err) => panic!("hash after docs/remand edit failed: {err}"),
    };
    assert_eq!(initial, after_docs_and_remand);

    let with_docs_initial = match compute_tree_hash(dir.path(), &[], false) {
        Ok(h) => h,
        Err(err) => panic!("hash with docs enabled failed: {err}"),
    };
    assert_ne!(initial, with_docs_initial);

    write_file(dir.path(), "src/app.ts", "export const v = 2;\n");
    let after_code_edit = match compute_tree_hash(dir.path(), &[], true) {
        Ok(h) => h,
        Err(err) => panic!("hash after code edit failed: {err}"),
    };
    assert_ne!(initial, after_code_edit);
}

#[test]
fn compute_tree_hash_respects_ignore_globs_gitignore_and_hidden_files() {
    let dir = init_repo();
    write_file(dir.path(), ".gitignore", "ignored.log\n");
    write_file(dir.path(), ".github/workflows/ci.yml", "name: ci\n");
    write_file(dir.path(), "fixtures/sample.ts", "export const f = 1;\n");
    write_file(dir.path(), "ignored.log", "noise 1\n");

    let globs = vec!["fixtures/**".to_owned()];
    let h1 = match compute_tree_hash(dir.path(), &globs, true) {
        Ok(h) => h,
        Err(err) => panic!("hash 1 failed: {err}"),
    };

    write_file(dir.path(), "ignored.log", "noise 2\n");
    write_file(dir.path(), "fixtures/sample.ts", "export const f = 2;\n");
    let h2 = match compute_tree_hash(dir.path(), &globs, true) {
        Ok(h) => h,
        Err(err) => panic!("hash 2 failed: {err}"),
    };
    assert_eq!(h1, h2);

    write_file(dir.path(), ".github/workflows/ci.yml", "name: ci-v2\n");
    let h3 = match compute_tree_hash(dir.path(), &globs, true) {
        Ok(h) => h,
        Err(err) => panic!("hash 3 failed: {err}"),
    };
    assert_ne!(h1, h3);
}
