use std::collections::{BTreeSet, HashSet};

use remand_core::config::CommentScope;
use remand_core::diagnostic::Diagnostic;
use tree_sitter::Node;

use crate::ast_util::{
    end_line, is_comment_node, is_rule_suppressed, make_diag, node_text, node_touches_added_line,
    start_col, start_line, strip_comment_delimiters, walk_tree,
};
use crate::language::GuardLang;
use crate::waivers::detect_comment_suppression;

pub(crate) struct CommentCheckContext<'a> {
    pub(crate) source: &'a str,
    pub(crate) file: &'a str,
    pub(crate) lang: GuardLang,
    pub(crate) scope: CommentScope,
    pub(crate) added_lines: &'a BTreeSet<usize>,
    pub(crate) allowed_prefixes: &'a [String],
    pub(crate) suppress_ts_rules: &'a HashSet<String>,
}

pub(crate) fn check_comments(root: Node<'_>, ctx: &CommentCheckContext<'_>) -> Vec<Diagnostic> {
    if ctx.scope == CommentScope::Off
        || is_rule_suppressed("RMD-CMT-001", ctx.lang, ctx.suppress_ts_rules)
    {
        return Vec::new();
    }

    let mut comments = Vec::new();
    walk_tree(root, |node| {
        if is_comment_node(node, ctx.lang) {
            comments.push(node);
        }
    });

    let mut diagnostics = Vec::new();
    let mut allowed_continuation: Option<(usize, usize)> = None;

    for (idx, &node) in comments.iter().enumerate() {
        let line = start_line(node);
        let col = start_col(node);
        let raw = node_text(node, ctx.source);
        let trimmed = raw.trim();

        let is_cont = allowed_continuation
            .is_some_and(|(prev_end, prev_col)| line == prev_end + 1 && col == prev_col);

        let allow_kind = classify_comment(ctx, node, raw, trimmed, &comments, idx);

        let allowed = match allow_kind {
            AllowKind::Continuable => {
                allowed_continuation = Some((end_line(node), col));
                true
            }
            AllowKind::Single => {
                allowed_continuation = None;
                true
            }
            AllowKind::None => {
                if is_cont && !is_waiver_or_directive_start(raw, ctx.lang, ctx.allowed_prefixes) {
                    allowed_continuation = Some((end_line(node), col));
                    true
                } else {
                    allowed_continuation = None;
                    false
                }
            }
        };

        if allowed {
            continue;
        }
        let in_scope = match ctx.scope {
            CommentScope::Off => false,
            CommentScope::All => true,
            CommentScope::Diff => node_touches_added_line(node, ctx.added_lines),
        };
        if !in_scope {
            continue;
        }
        if let Some(diag) = make_diag(
            "RMD-CMT-001",
            ctx.file,
            node,
            "non-contract narrative comment; delete or rewrite with WHY:/INVARIANT:/SAFETY:/WARNING:".to_owned(),
        ) {
            diagnostics.push(diag);
        }
    }

    diagnostics
}

enum AllowKind {
    None,
    Single,
    Continuable,
}

fn classify_comment(
    ctx: &CommentCheckContext<'_>,
    node: Node<'_>,
    raw: &str,
    trimmed: &str,
    comments: &[Node<'_>],
    idx: usize,
) -> AllowKind {
    if start_line(node) == 1 && trimmed.starts_with("#!") {
        return AllowKind::Single;
    }
    if ctx.lang == GuardLang::Rust && is_rustdoc_comment(trimmed) {
        return AllowKind::Single;
    }
    let body = strip_comment_delimiters(raw);
    if body.is_empty() {
        return AllowKind::None;
    }
    if is_license_or_generated(body) {
        return AllowKind::Continuable;
    }
    if starts_with_allowed_prefix(body, ctx.allowed_prefixes) {
        return AllowKind::Single;
    }
    if is_tooling_directive(raw, body, ctx.lang)
        || detect_comment_suppression(raw, ctx.lang).is_some()
    {
        return AllowKind::Single;
    }
    match ctx.lang {
        GuardLang::TypeScript | GuardLang::Tsx | GuardLang::JavaScript => {
            if is_tsdoc_comment(trimmed, body, node) {
                return AllowKind::Single;
            }
        }
        GuardLang::Go => {
            if is_go_doc_comment(comments, idx, ctx.source) {
                return AllowKind::Continuable;
            }
        }
        GuardLang::Rust | GuardLang::Python => {}
    }
    AllowKind::None
}

fn is_waiver_or_directive_start(raw: &str, lang: GuardLang, allowed_prefixes: &[String]) -> bool {
    let body = strip_comment_delimiters(raw);
    starts_with_allowed_prefix(body, allowed_prefixes)
        || is_tooling_directive(raw, body, lang)
        || detect_comment_suppression(raw, lang).is_some()
}

fn is_license_or_generated(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("spdx-license-identifier:")
        || lower.starts_with("copyright ")
        || lower.starts_with("copyright (c)")
        || lower.contains("licensed under")
        || lower.contains("all rights reserved")
        || lower.contains("@generated")
        || (lower.contains("code generated") && lower.contains("do not edit"))
}

fn starts_with_allowed_prefix(body: &str, allowed_prefixes: &[String]) -> bool {
    for prefix in allowed_prefixes {
        if prefix == "WAIVER" {
            if body.starts_with("WAIVER(") {
                return true;
            }
        } else if let Some(rest) = body.strip_prefix(prefix.as_str())
            && rest.starts_with(':')
        {
            return true;
        }
    }
    false
}

fn is_tooling_directive(raw: &str, body: &str, lang: GuardLang) -> bool {
    let lower = body.to_ascii_lowercase();
    match lang {
        GuardLang::TypeScript | GuardLang::Tsx | GuardLang::JavaScript => {
            raw.trim_start().starts_with("/// <reference")
                || lower.starts_with("@ts-check")
                || lower.starts_with("@vitest-environment")
                || lower.starts_with("@jest-environment")
                || lower.starts_with("@vite-ignore")
                || lower.starts_with("@__pure__")
                || lower.starts_with("@__no_side_effects__")
                || lower.starts_with("@jsx")
                || lower.starts_with("prettier-ignore")
                || lower.starts_with("webpackchunkname")
                || lower.starts_with("# sourcemappingurl=")
                || lower.starts_with("# sourceurl=")
                || lower.starts_with("#region")
                || lower.starts_with("#endregion")
        }
        GuardLang::Rust => {
            lower.starts_with("rustfmt::skip")
                || lower.starts_with("tarpaulin")
                || lower.starts_with("clippy::")
        }
        GuardLang::Python => {
            lower.starts_with("type:")
                || lower.starts_with("mypy:")
                || lower.starts_with("pyright:")
                || lower.starts_with("fmt:")
                || lower.starts_with("isort:")
                || lower.contains("coding:")
                || lower.contains("coding=")
        }
        GuardLang::Go => {
            let trimmed = raw.trim_start();
            trimmed.starts_with("//go:")
                || trimmed.starts_with("//export ")
                || lower.starts_with("+build ")
        }
    }
}

fn is_tsdoc_comment(trimmed: &str, body: &str, node: Node<'_>) -> bool {
    if !trimmed.starts_with("/**") || trimmed.starts_with("/**/") {
        return false;
    }
    if body.contains("@packageDocumentation") || body.contains("@module") {
        return true;
    }
    let Some(next) = next_non_comment_named_sibling(node) else {
        return false;
    };
    matches!(
        next.kind(),
        "export_statement"
            | "function_declaration"
            | "class_declaration"
            | "abstract_class_declaration"
            | "interface_declaration"
            | "type_alias_declaration"
            | "enum_declaration"
            | "method_definition"
            | "public_field_definition"
            | "property_signature"
            | "method_signature"
    ) || (next.kind() == "lexical_declaration"
        && next.parent().is_some_and(|p| p.kind() == "program"))
}

fn is_rustdoc_comment(trimmed: &str) -> bool {
    (trimmed.starts_with("///") && !trimmed.starts_with("////"))
        || trimmed.starts_with("//!")
        || (trimmed.starts_with("/**")
            && !trimmed.starts_with("/**/")
            && !trimmed.starts_with("/***"))
        || trimmed.starts_with("/*!")
}

fn is_go_doc_comment(comments: &[Node<'_>], idx: usize, source: &str) -> bool {
    let mut group_end = idx;
    while group_end + 1 < comments.len() {
        let cur = comments[group_end];
        let next = comments[group_end + 1];
        if start_line(next) == end_line(cur) + 1 && start_col(next) == start_col(cur) {
            group_end += 1;
        } else {
            break;
        }
    }
    let last = comments[group_end];
    let Some(target) = next_non_comment_named_sibling(last) else {
        return false;
    };
    if start_line(target) != end_line(last) + 1 {
        return false;
    }
    match target.kind() {
        "package_clause" => true,
        "function_declaration" | "method_declaration" => target
            .child_by_field_name("name")
            .is_some_and(|name| is_go_exported(node_text(name, source))),
        "type_declaration" => go_decl_has_exported_name(target, "type_spec", source),
        "var_declaration" => go_decl_has_exported_name(target, "var_spec", source),
        "const_declaration" => go_decl_has_exported_name(target, "const_spec", source),
        _ => false,
    }
}

fn go_decl_has_exported_name(decl: Node<'_>, spec_kind: &str, source: &str) -> bool {
    let mut cursor = decl.walk();
    for child in decl.named_children(&mut cursor) {
        if child.kind() == spec_kind
            && let Some(name) = child.child_by_field_name("name")
            && is_go_exported(node_text(name, source))
        {
            return true;
        }
    }
    false
}

fn is_go_exported(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_uppercase())
}

fn next_non_comment_named_sibling(node: Node<'_>) -> Option<Node<'_>> {
    let mut cur = node.next_named_sibling();
    while let Some(sib) = cur {
        if sib.kind() != "comment" && sib.kind() != "line_comment" && sib.kind() != "block_comment"
        {
            return Some(sib);
        }
        cur = sib.next_named_sibling();
    }
    None
}
