use std::collections::{BTreeSet, HashSet};

use remand_core::diagnostic::Diagnostic;
use tree_sitter::Node;

use crate::language::GuardLang;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WaiverComment {
    None,
    Valid,
    Empty,
}

pub(crate) fn node_text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    source.get(node.byte_range()).unwrap_or("")
}

pub(crate) fn start_line(node: Node<'_>) -> usize {
    node.start_position().row + 1
}

pub(crate) fn start_col(node: Node<'_>) -> usize {
    node.start_position().column + 1
}

pub(crate) fn end_line(node: Node<'_>) -> usize {
    node.end_position().row + 1
}

pub(crate) fn end_col(node: Node<'_>) -> usize {
    node.end_position().column + 1
}

pub(crate) fn node_touches_added_line(node: Node<'_>, added_lines: &BTreeSet<usize>) -> bool {
    if added_lines.is_empty() {
        return false;
    }
    let start = start_line(node);
    let end = end_line(node);
    added_lines.range(start..=end).next().is_some()
}

pub(crate) fn walk_tree<'tree>(root: Node<'tree>, mut f: impl FnMut(Node<'tree>)) {
    let mut cursor = root.walk();
    let mut visited_children = false;
    loop {
        if !visited_children {
            f(cursor.node());
            if cursor.goto_first_child() {
                continue;
            }
        }
        if cursor.goto_next_sibling() {
            visited_children = false;
        } else if cursor.goto_parent() {
            visited_children = true;
        } else {
            break;
        }
    }
}

pub(crate) fn is_comment_node(node: Node<'_>, lang: GuardLang) -> bool {
    match lang {
        GuardLang::Rust => matches!(node.kind(), "line_comment" | "block_comment"),
        GuardLang::TypeScript
        | GuardLang::Tsx
        | GuardLang::JavaScript
        | GuardLang::Python
        | GuardLang::Go => node.kind() == "comment",
    }
}

pub(crate) fn is_rule_suppressed(
    rule_id: &str,
    lang: GuardLang,
    suppress_ts_rules: &HashSet<String>,
) -> bool {
    if rule_id == "RMD-WVR-001" || !lang.is_js_ts() {
        return false;
    }
    suppress_ts_rules.contains(rule_id)
}

pub(crate) fn make_diag(
    rule_id: &str,
    file: &str,
    node: Node<'_>,
    summary: String,
) -> Option<Diagnostic> {
    let mut diag =
        Diagnostic::from_catalog(rule_id, file, start_line(node), start_col(node), summary)?;
    diag.end_line = Some(end_line(node));
    diag.end_col = Some(end_col(node));
    Some(diag)
}

pub(crate) fn strip_comment_delimiters(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("///") {
        return rest.trim();
    }
    if let Some(rest) = trimmed.strip_prefix("//!") {
        return rest.trim();
    }
    if let Some(rest) = trimmed.strip_prefix("//") {
        return rest.trim();
    }
    if let Some(rest) = trimmed.strip_prefix("/**") {
        return rest.strip_suffix("*/").unwrap_or(rest).trim();
    }
    if let Some(rest) = trimmed.strip_prefix("/*!") {
        return rest.strip_suffix("*/").unwrap_or(rest).trim();
    }
    if let Some(rest) = trimmed.strip_prefix("/*") {
        return rest.strip_suffix("*/").unwrap_or(rest).trim();
    }
    if let Some(rest) = trimmed.strip_prefix('#') {
        return rest.trim();
    }
    trimmed
}

pub(crate) fn parse_waiver_comment(raw: &str) -> WaiverComment {
    let body = strip_comment_delimiters(raw);
    let mut search_from = 0usize;

    while let Some(rel) = body.get(search_from..).and_then(|s| s.find("WAIVER(")) {
        let start = search_from + rel;
        let preceded_by_ident = body[..start]
            .chars()
            .next_back()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_');
        if preceded_by_ident {
            search_from = start + "WAIVER(".len();
            continue;
        }
        let after_open = start + "WAIVER(".len();
        let Some(rest) = body.get(after_open..) else {
            return WaiverComment::Empty;
        };
        let Some(close_rel) = rest.find(')') else {
            return WaiverComment::Empty;
        };
        let reason = rest[..close_rel].trim();
        let after_close = rest[close_rel + 1..].trim_start();
        let Some(after_colon) = after_close.strip_prefix(':') else {
            return WaiverComment::Empty;
        };
        let explanation = after_colon.trim();
        let valid_explanation =
            !explanation.is_empty() && !explanation.starts_with("//") && explanation != "#";
        if !reason.is_empty() && valid_explanation {
            return WaiverComment::Valid;
        }
        return WaiverComment::Empty;
    }

    WaiverComment::None
}

pub(crate) fn is_in_rust_cfg_test(node: Node<'_>, source: &str) -> bool {
    let mut cur = Some(node);
    while let Some(current) = cur {
        if has_preceding_cfg_test_attr(current, source) {
            return true;
        }
        if matches!(current.kind(), "source_file" | "declaration_list")
            && has_inner_cfg_test_attr(current, source)
        {
            return true;
        }
        cur = current.parent();
    }
    false
}

fn has_preceding_cfg_test_attr(node: Node<'_>, source: &str) -> bool {
    let mut prev = node.prev_sibling();
    while let Some(sib) = prev {
        match sib.kind() {
            "attribute_item" => {
                if is_cfg_test_attribute_text(node_text(sib, source)) {
                    return true;
                }
            }
            "line_comment" | "block_comment" => {}
            _ => break,
        }
        prev = sib.prev_sibling();
    }
    false
}

fn has_inner_cfg_test_attr(container: Node<'_>, source: &str) -> bool {
    let mut cursor = container.walk();
    for child in container.children(&mut cursor) {
        match child.kind() {
            "inner_attribute_item" => {
                if is_cfg_test_attribute_text(node_text(child, source)) {
                    return true;
                }
            }
            "{" | "line_comment" | "block_comment" => {}
            _ => break,
        }
    }
    false
}

fn is_cfg_test_attribute_text(raw: &str) -> bool {
    let compact: String = raw.chars().filter(|ch| !ch.is_whitespace()).collect();
    let Some(inner) = compact
        .strip_prefix("#![")
        .or_else(|| compact.strip_prefix("#["))
        .and_then(|s| s.strip_suffix(']'))
    else {
        return false;
    };
    let Some(cfg_args) = inner.strip_prefix("cfg(").and_then(|s| s.strip_suffix(')')) else {
        return false;
    };
    if cfg_args == "test" {
        return true;
    }
    let Some(all_args) = cfg_args
        .strip_prefix("all(")
        .and_then(|s| s.strip_suffix(')'))
    else {
        return false;
    };
    split_top_level_commas(all_args)
        .into_iter()
        .any(|arg| arg == "test")
}

fn split_top_level_commas(input: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in input.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&input[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    parts.push(&input[start..]);
    parts
}

pub(crate) fn unwrap_rust_parens(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        let Some(inner) = node.named_child(0) else {
            break;
        };
        node = inner;
    }
    node
}

pub(crate) fn first_non_comment_named_child(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find(|child| child.kind() != "comment")
}
