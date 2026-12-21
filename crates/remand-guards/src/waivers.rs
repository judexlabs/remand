use std::collections::{BTreeMap, BTreeSet};

use remand_core::config::Mode;
use remand_core::diagnostic::Diagnostic;
use tree_sitter::Node;

use crate::ast_util::{
    WaiverComment, end_line, is_comment_node, make_diag, node_text, node_touches_added_line,
    parse_waiver_comment, start_line, strip_comment_delimiters, walk_tree,
};
use crate::language::GuardLang;

pub(crate) fn check_waivers(
    root: Node<'_>,
    source: &str,
    file: &str,
    lang: GuardLang,
    added_lines: &BTreeSet<usize>,
    mode: Mode,
) -> Vec<Diagnostic> {
    if added_lines.is_empty() {
        return Vec::new();
    }

    let mut waiver_by_line: BTreeMap<usize, WaiverComment> = BTreeMap::new();
    let mut comment_nodes = Vec::new();
    let mut rust_attrs = Vec::new();

    walk_tree(root, |node| {
        if is_comment_node(node, lang) {
            let status = parse_waiver_comment(node_text(node, source));
            if status != WaiverComment::None {
                for line in start_line(node)..=end_line(node) {
                    waiver_by_line
                        .entry(line)
                        .and_modify(|existing| {
                            if *existing != WaiverComment::Valid || status == WaiverComment::Empty {
                                *existing = status.clone();
                            }
                        })
                        .or_insert_with(|| status.clone());
                }
            }
            comment_nodes.push(node);
        } else if lang == GuardLang::Rust
            && matches!(node.kind(), "attribute_item" | "inner_attribute_item")
        {
            rust_attrs.push(node);
        }
    });

    let mut diagnostics = Vec::new();

    for node in comment_nodes {
        if !node_touches_added_line(node, added_lines) {
            continue;
        }
        let text = node_text(node, source);
        let waiver_status = parse_waiver_comment(text);
        let has_suppression = detect_comment_suppression(text, lang);

        match waiver_status {
            WaiverComment::Valid => {
                if mode == Mode::Agent {
                    push_diag(
                        &mut diagnostics,
                        file,
                        node,
                        "WAIVER(...) comment added in agent mode; escalate to a human reviewer",
                    );
                }
            }
            WaiverComment::Empty => {
                push_diag(
                    &mut diagnostics,
                    file,
                    node,
                    "empty or incomplete WAIVER(...) comment; require WAIVER(reason): <explanation>",
                );
            }
            WaiverComment::None => {
                if let Some(directive) = has_suppression {
                    evaluate_suppression(
                        &mut diagnostics,
                        file,
                        node,
                        directive,
                        mode,
                        &waiver_by_line,
                    );
                }
            }
        }
    }

    for node in rust_attrs {
        if !node_touches_added_line(node, added_lines) {
            continue;
        }
        if let Some(directive) = detect_rust_allow_attr(node, source) {
            evaluate_suppression(
                &mut diagnostics,
                file,
                node,
                directive,
                mode,
                &waiver_by_line,
            );
        }
    }

    diagnostics
}

fn evaluate_suppression(
    diagnostics: &mut Vec<Diagnostic>,
    file: &str,
    node: Node<'_>,
    directive: &str,
    mode: Mode,
    waiver_by_line: &BTreeMap<usize, WaiverComment>,
) {
    if mode == Mode::Agent {
        push_diag(
            diagnostics,
            file,
            node,
            &format!("unapproved suppression directive `{directive}` added in agent mode"),
        );
        return;
    }

    let line = start_line(node);
    let same_line_ok = waiver_by_line.get(&line) == Some(&WaiverComment::Valid);
    let prev_line_ok = line > 1 && waiver_by_line.get(&(line - 1)) == Some(&WaiverComment::Valid);
    if !same_line_ok && !prev_line_ok {
        push_diag(
            diagnostics,
            file,
            node,
            &format!(
                "suppression directive `{directive}` lacks a valid WAIVER(reason): <explanation> comment"
            ),
        );
    }
}

fn push_diag(diagnostics: &mut Vec<Diagnostic>, file: &str, node: Node<'_>, summary: &str) {
    if let Some(diag) = make_diag("RMD-WVR-001", file, node, summary.to_owned()) {
        diagnostics.push(diag);
    }
}

pub(crate) fn detect_comment_suppression(raw: &str, lang: GuardLang) -> Option<&'static str> {
    let body = strip_comment_delimiters(raw);
    let lower = body.to_ascii_lowercase();
    match lang {
        GuardLang::TypeScript | GuardLang::Tsx | GuardLang::JavaScript => {
            for pattern in [
                "oxlint-disable-next-line",
                "oxlint-disable-line",
                "oxlint-disable",
                "eslint-disable-next-line",
                "eslint-disable-line",
                "eslint-disable",
                "biome-ignore",
                "@ts-expect-error",
                "@ts-ignore",
                "@ts-nocheck",
                "istanbul ignore",
                "c8 ignore",
                "v8 ignore",
            ] {
                if lower.contains(pattern) {
                    return Some(pattern);
                }
            }
            None
        }
        GuardLang::Python => {
            if matches_directive_word(&lower, "ruff: noqa")
                || matches_directive_word(&lower, "ruff:noqa")
            {
                return Some("ruff: noqa");
            }
            if matches_directive_word(&lower, "noqa") {
                return Some("noqa");
            }
            if matches_colon_directive(&lower, "type", "ignore") {
                return Some("type: ignore");
            }
            if matches_colon_directive(&lower, "pyright", "ignore") {
                return Some("pyright: ignore");
            }
            if matches_colon_directive(&lower, "pylint", "disable") {
                return Some("pylint: disable");
            }
            if lower.contains("pragma: no cover") || lower.contains("pragma:no cover") {
                return Some("pragma: no cover");
            }
            None
        }
        GuardLang::Go => {
            if lower.starts_with("nolint")
                && is_directive_boundary(lower.as_bytes().get("nolint".len()).copied())
            {
                return Some("nolint");
            }
            if lower.starts_with("lint:ignore") {
                return Some("lint:ignore");
            }
            if lower.starts_with("gosec:disable") {
                return Some("gosec:disable");
            }
            None
        }
        GuardLang::Rust => None,
    }
}

fn matches_directive_word(lower: &str, word: &str) -> bool {
    let mut from = 0usize;
    while let Some(rel) = lower.get(from..).and_then(|s| s.find(word)) {
        let start = from + rel;
        let end = start + word.len();
        let before_ok = start == 0
            || lower[..start]
                .chars()
                .next_back()
                .is_some_and(|ch| ch.is_whitespace() || ch == '#' || ch == ';' || ch == ',');
        let after_ok = is_directive_boundary(lower.as_bytes().get(end).copied());
        if before_ok && after_ok {
            return true;
        }
        from = start + 1;
    }
    false
}

fn matches_colon_directive(lower: &str, key: &str, value: &str) -> bool {
    let mut from = 0usize;
    while let Some(rel) = lower.get(from..).and_then(|s| s.find(key)) {
        let start = from + rel;
        let before_ok = start == 0
            || lower[..start]
                .chars()
                .next_back()
                .is_some_and(|ch| ch.is_whitespace() || ch == '#');
        let rest = &lower[start + key.len()..];
        if before_ok
            && let Some(after_colon) = rest.trim_start().strip_prefix(':')
            && let Some(after_val) = after_colon.trim_start().strip_prefix(value)
            && is_directive_boundary(after_val.as_bytes().first().copied())
        {
            return true;
        }
        from = start + 1;
    }
    false
}

fn is_directive_boundary(next: Option<u8>) -> bool {
    next.is_none_or(|b| !b.is_ascii_alphanumeric() && b != b'_')
}

fn detect_rust_allow_attr(node: Node<'_>, source: &str) -> Option<&'static str> {
    let mut cursor = node.walk();
    let attr = node
        .named_children(&mut cursor)
        .find(|child| child.kind() == "attribute")?;
    let mut attr_cursor = attr.walk();
    let head = attr.named_children(&mut attr_cursor).next()?;
    let head_text = node_text(head, source);

    if head_text == "allow" {
        return Some("#[allow(...)]");
    }
    if head_text == "cfg_attr" {
        let text = node_text(attr, source);
        let compact: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
        if compact.contains(",allow(") {
            return Some("#[cfg_attr(..., allow(...))]");
        }
    }
    None
}
