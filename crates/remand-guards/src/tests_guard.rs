use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use globset::GlobSet;
use rayon::prelude::*;
use remand_core::config::Mode;
use remand_core::diagnostic::Diagnostic;
use remand_core::diff::{DiffSnapshot, FileChangeKind};
use remand_core::progress::{ProgressEvent, ProgressReporter};
use tree_sitter::Node;

use crate::GuardError;
use crate::ast_util::{
    WaiverComment, is_comment_node, is_rule_suppressed, make_diag, node_text,
    node_touches_added_line, parse_waiver_comment, walk_tree,
};
use crate::language::{GuardLang, is_generated_file, normalize_rel_path};
use crate::parser;
use crate::tests_guard_go::{check_go_test_file, count_go_tests};
use crate::tests_guard_js::{check_js_test_file, count_js_tests};
use crate::tests_guard_py::{check_python_test_file, count_python_tests};
use crate::tests_guard_rust::{check_rust_test_file, count_rust_tests};
use crate::waivers::detect_comment_suppression;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TestCounts {
    pub(crate) test_blocks: usize,
    pub(crate) assertions: usize,
}

pub(crate) struct TestCheckContext<'a> {
    pub(crate) source: &'a str,
    pub(crate) file: &'a str,
    pub(crate) lang: GuardLang,
    pub(crate) is_test_file: bool,
    pub(crate) in_diff: bool,
    pub(crate) added_lines: &'a BTreeSet<usize>,
    pub(crate) suppress_ts_rules: &'a HashSet<String>,
}

pub(crate) fn check_file_tests(root: Node<'_>, ctx: &TestCheckContext<'_>) -> Vec<Diagnostic> {
    if !ctx.in_diff || ctx.added_lines.is_empty() {
        return Vec::new();
    }
    if !ctx.is_test_file && ctx.lang != GuardLang::Rust {
        return Vec::new();
    }

    let mut diagnostics = Vec::new();
    match ctx.lang {
        GuardLang::TypeScript | GuardLang::Tsx | GuardLang::JavaScript => {
            check_js_test_file(root, ctx, &mut diagnostics);
        }
        GuardLang::Rust => {
            check_rust_test_file(root, ctx, &mut diagnostics);
        }
        GuardLang::Python => {
            check_python_test_file(root, ctx, &mut diagnostics);
        }
        GuardLang::Go => {
            check_go_test_file(root, ctx, &mut diagnostics);
        }
    }
    diagnostics
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum LangFamily {
    JsTs,
    Rust,
    Python,
    Go,
}

impl LangFamily {
    fn from_lang(lang: GuardLang) -> Self {
        match lang {
            GuardLang::TypeScript | GuardLang::Tsx | GuardLang::JavaScript => Self::JsTs,
            GuardLang::Rust => Self::Rust,
            GuardLang::Python => Self::Python,
            GuardLang::Go => Self::Go,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::JsTs => "js/ts",
            Self::Rust => "rust",
            Self::Python => "python",
            Self::Go => "go",
        }
    }
}

#[derive(Default)]
struct FamilyDelta {
    total_base: TestCounts,
    total_curr: TestCounts,
    shrinking: BTreeMap<String, bool>,
    waiver_in_file: BTreeSet<String>,
}

struct FileErosionDelta {
    curr_path: String,
    base_path: String,
    base_family: Option<LangFamily>,
    curr_family: Option<LangFamily>,
    base_counts: TestCounts,
    curr_counts: TestCounts,
    had_current: bool,
    waived_curr_file: bool,
}

pub(crate) fn check_assertion_erosion(
    diff: &DiffSnapshot,
    exclude_set: &GlobSet,
    mode: Mode,
    progress: &dyn ProgressReporter,
) -> Result<Vec<Diagnostic>, GuardError> {
    if !diff.files.is_empty() {
        progress.emit(ProgressEvent::TaskUpdate {
            id: "guards".to_owned(),
            detail: "checking assertion erosion".to_owned(),
        });
    }

    let file_deltas: Result<Vec<Option<FileErosionDelta>>, GuardError> = diff
        .files
        .par_iter()
        .map(|changed| {
            let curr_path = normalize_rel_path(&changed.path);
            let from_path = match &changed.kind {
                FileChangeKind::Renamed { from } => Some(normalize_rel_path(from)),
                _ => None,
            };
            let base_path = from_path.as_deref().unwrap_or(curr_path.as_str());

            let curr_lang = GuardLang::from_path(Path::new(&curr_path));
            let base_lang = GuardLang::from_path(Path::new(base_path));

            let include_base = !exclude_set.is_match(base_path)
                && base_lang.is_some_and(|lang| {
                    lang == GuardLang::Rust || GuardLang::is_test_path(base_path, lang)
                });
            let include_curr = !exclude_set.is_match(&curr_path)
                && changed.kind != FileChangeKind::Deleted
                && curr_lang.is_some_and(|lang| {
                    lang == GuardLang::Rust || GuardLang::is_test_path(&curr_path, lang)
                });

            if !include_base && !include_curr {
                return Ok(None);
            }

            let mut base_counts = TestCounts::default();
            if include_base
                && let (Some(lang), Some(content)) = (base_lang, changed.base_content.as_deref())
                && !is_generated_file(base_path, content)
            {
                let tree = parser::parse_source(lang, content, base_path)?;
                let is_test = GuardLang::is_test_path(base_path, lang);
                base_counts = count_file_tests(tree.root_node(), content, lang, is_test);
            }

            let mut curr_counts = TestCounts::default();
            let mut waived_curr_file = false;
            if include_curr
                && let (Some(lang), Some(content)) = (curr_lang, changed.current_content.as_deref())
                && !is_generated_file(&curr_path, content)
            {
                let tree = parser::parse_source(lang, content, &curr_path)?;
                let is_test = GuardLang::is_test_path(&curr_path, lang);
                curr_counts = count_file_tests(tree.root_node(), content, lang, is_test);
                if mode != Mode::Agent
                    && (is_test || base_counts.test_blocks > 0 || base_counts.assertions > 0)
                    && has_added_test_waiver(tree.root_node(), content, lang, &changed.added_lines)
                {
                    waived_curr_file = true;
                }
            }

            Ok(Some(FileErosionDelta {
                base_path: base_path.to_owned(),
                curr_path,
                base_family: include_base
                    .then_some(base_lang)
                    .flatten()
                    .map(LangFamily::from_lang),
                curr_family: include_curr
                    .then_some(curr_lang)
                    .flatten()
                    .map(LangFamily::from_lang),
                base_counts,
                curr_counts,
                had_current: changed.current_content.is_some(),
                waived_curr_file,
            }))
        })
        .collect();

    // WHY: Bucket deltas per language family so another language cannot mask deleted assertions while same-language moves pass.
    let mut by_family: BTreeMap<LangFamily, FamilyDelta> = BTreeMap::new();
    for item in file_deltas?.into_iter().flatten() {
        if item.waived_curr_file
            && let Some(curr_family) = item.curr_family
        {
            by_family
                .entry(curr_family)
                .or_default()
                .waiver_in_file
                .insert(item.curr_path.clone());
        }
        if let Some(fam) = item.base_family {
            let entry = by_family.entry(fam).or_default();
            entry.total_base.test_blocks += item.base_counts.test_blocks;
            entry.total_base.assertions += item.base_counts.assertions;
        }
        if let Some(fam) = item.curr_family {
            let entry = by_family.entry(fam).or_default();
            entry.total_curr.test_blocks += item.curr_counts.test_blocks;
            entry.total_curr.assertions += item.curr_counts.assertions;
        }
        if let Some(fam) = item.base_family {
            if item.curr_family == Some(fam) {
                if item.curr_counts.test_blocks < item.base_counts.test_blocks
                    || item.curr_counts.assertions < item.base_counts.assertions
                {
                    by_family
                        .entry(fam)
                        .or_default()
                        .shrinking
                        .insert(item.curr_path, item.had_current);
                }
            } else if item.base_counts.test_blocks > 0 || item.base_counts.assertions > 0 {
                by_family
                    .entry(fam)
                    .or_default()
                    .shrinking
                    .insert(item.base_path, false);
            }
        }
    }

    let mut out = Vec::new();
    for (family, delta) in by_family {
        if delta.total_curr.test_blocks >= delta.total_base.test_blocks
            && delta.total_curr.assertions >= delta.total_base.assertions
        {
            continue;
        }

        let any_editable_shrinking = delta.shrinking.values().any(|&had_current| had_current);
        let waived = if mode == Mode::Agent {
            false
        } else if any_editable_shrinking {
            delta
                .shrinking
                .iter()
                .filter(|(_, had_current)| **had_current)
                .all(|(path, _)| delta.waiver_in_file.contains(path))
        } else {
            !delta.waiver_in_file.is_empty()
        };
        if waived {
            continue;
        }

        let Some((anchor_file, _)) = delta.shrinking.iter().next() else {
            continue;
        };
        let delta_tests =
            delta.total_curr.test_blocks as isize - delta.total_base.test_blocks as isize;
        let delta_asserts =
            delta.total_curr.assertions as isize - delta.total_base.assertions as isize;
        let label = family.label();
        let summary = if delta.shrinking.len() > 1 {
            let affected: Vec<&str> = delta.shrinking.keys().map(String::as_str).collect();
            format!(
                "net test/assertion reduction across diff for {label} (tests: {} -> {} ({delta_tests:+}), assertions: {} -> {} ({delta_asserts:+})); shrinking files: {}",
                delta.total_base.test_blocks,
                delta.total_curr.test_blocks,
                delta.total_base.assertions,
                delta.total_curr.assertions,
                affected.join(", ")
            )
        } else {
            format!(
                "net test/assertion reduction across diff for {label} (tests: {} -> {} ({delta_tests:+}), assertions: {} -> {} ({delta_asserts:+}))",
                delta.total_base.test_blocks,
                delta.total_curr.test_blocks,
                delta.total_base.assertions,
                delta.total_curr.assertions
            )
        };

        if let Some(diag) = Diagnostic::from_catalog("RMD-TST-002", anchor_file, 1, 1, summary) {
            out.push(diag);
        }
    }
    Ok(out)
}

fn count_file_tests(root: Node<'_>, source: &str, lang: GuardLang, is_test: bool) -> TestCounts {
    match lang {
        GuardLang::TypeScript | GuardLang::Tsx | GuardLang::JavaScript => {
            count_js_tests(root, source)
        }
        GuardLang::Rust => count_rust_tests(root, source, is_test),
        GuardLang::Python => count_python_tests(root, source),
        GuardLang::Go => count_go_tests(root, source),
    }
}

fn has_added_test_waiver(
    root: Node<'_>,
    source: &str,
    lang: GuardLang,
    added_lines: &BTreeSet<usize>,
) -> bool {
    if added_lines.is_empty() {
        return false;
    }
    let mut found = false;
    walk_tree(root, |node| {
        if found || !is_comment_node(node, lang) || !node_touches_added_line(node, added_lines) {
            return;
        }
        let text = node_text(node, source);
        if parse_waiver_comment(text) == WaiverComment::Valid
            && detect_comment_suppression(text, lang).is_none()
        {
            found = true;
        }
    });
    found
}

pub(super) fn push_diag(
    diagnostics: &mut Vec<Diagnostic>,
    rule_id: &str,
    file: &str,
    node: Node<'_>,
    summary: String,
) {
    if let Some(diag) = make_diag(rule_id, file, node, summary) {
        diagnostics.push(diag);
    }
}

pub(super) fn is_suppressed_test_rule(
    rule_id: &str,
    lang: GuardLang,
    suppress_ts_rules: &HashSet<String>,
) -> bool {
    if !matches!(rule_id, "RMD-TST-004" | "RMD-TST-005" | "RMD-INT-003") {
        return false;
    }
    is_rule_suppressed(rule_id, lang, suppress_ts_rules)
}

pub(super) fn normalize_literal(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        return format!("\"{}\"", &trimmed[1..trimmed.len() - 1]);
    }
    trimmed.chars().filter(|ch| !ch.is_whitespace()).collect()
}

pub(super) fn parse_positive_int(raw: &str) -> Option<u64> {
    let cleaned: String = raw.trim().chars().filter(|ch| *ch != '_').collect();
    let val = cleaned.parse::<u64>().ok()?;
    (val > 0).then_some(val)
}
