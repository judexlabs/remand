use std::collections::{BTreeSet, HashSet};

use remand_core::diagnostic::Diagnostic;
use tree_sitter::Node;

use crate::ast_util::{
    first_non_comment_named_child, is_in_rust_cfg_test, is_rule_suppressed, make_diag, node_text,
    node_touches_added_line, unwrap_rust_parens, walk_tree,
};
use crate::errors_py_go::{check_go_node, check_python_node};
use crate::language::GuardLang;

pub(crate) struct ErrorCheckOutput {
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) rust_unwrap_count: usize,
    pub(crate) ts_any_count: usize,
}

pub(crate) struct ErrorCheckContext<'a> {
    pub(crate) source: &'a str,
    pub(crate) file: &'a str,
    pub(crate) lang: GuardLang,
    pub(crate) in_diff: bool,
    pub(crate) added_lines: &'a BTreeSet<usize>,
    pub(crate) suppress_ts_rules: &'a HashSet<String>,
}

pub(crate) fn check_errors_and_ratchets(
    root: Node<'_>,
    ctx: &ErrorCheckContext<'_>,
) -> ErrorCheckOutput {
    let mut out = ErrorCheckOutput {
        diagnostics: Vec::new(),
        rust_unwrap_count: 0,
        ts_any_count: 0,
    };
    let suppress_int_001 = is_rule_suppressed("RMD-INT-001", ctx.lang, ctx.suppress_ts_rules);
    let suppress_int_002 = is_rule_suppressed("RMD-INT-002", ctx.lang, ctx.suppress_ts_rules);
    let is_pyi = ctx.file.ends_with(".pyi");

    walk_tree(root, |node| match ctx.lang {
        GuardLang::TypeScript | GuardLang::Tsx | GuardLang::JavaScript => {
            check_js_ts_node(node, ctx, suppress_int_001, suppress_int_002, &mut out);
        }
        GuardLang::Rust => {
            check_rust_node(
                node,
                ctx.source,
                ctx.file,
                ctx.in_diff,
                ctx.added_lines,
                &mut out,
            );
        }
        GuardLang::Python => {
            if ctx.in_diff && node_touches_added_line(node, ctx.added_lines) {
                check_python_node(node, ctx.source, ctx.file, is_pyi, &mut out.diagnostics);
            }
        }
        GuardLang::Go => {
            if ctx.in_diff && node_touches_added_line(node, ctx.added_lines) {
                check_go_node(node, ctx.source, ctx.file, &mut out.diagnostics);
            }
        }
    });

    out
}

fn check_js_ts_node(
    node: Node<'_>,
    ctx: &ErrorCheckContext<'_>,
    suppress_int_001: bool,
    suppress_int_002: bool,
    out: &mut ErrorCheckOutput,
) {
    let touches_diff = ctx.in_diff && node_touches_added_line(node, ctx.added_lines);
    match node.kind() {
        "catch_clause" if touches_diff && !suppress_int_001 => {
            if let Some(body) = node.child_by_field_name("body")
                && is_empty_block(body)
            {
                push_diag(
                    &mut out.diagnostics,
                    "RMD-INT-001",
                    ctx.file,
                    node,
                    "empty catch block swallows error",
                );
            }
        }
        "call_expression" if touches_diff && !suppress_int_001 => {
            if let Some(reason) = detect_empty_promise_catch(node, ctx.source) {
                push_diag(&mut out.diagnostics, "RMD-INT-001", ctx.file, node, reason);
            }
        }
        "as_expression" => {
            if is_double_type_assertion(node, ctx.source) {
                out.ts_any_count += 1;
                if touches_diff && !suppress_int_002 {
                    push_diag(
                        &mut out.diagnostics,
                        "RMD-INT-002",
                        ctx.file,
                        node,
                        "double type assertion (`as unknown as` / `as any as`) bypasses type safety",
                    );
                }
            }
        }
        "predefined_type" if node_text(node, ctx.source) == "any" => {
            if is_inside_double_assertion_middle(node, ctx.source) {
                return;
            }
            out.ts_any_count += 1;
            if touches_diff && !suppress_int_002 {
                push_diag(
                    &mut out.diagnostics,
                    "RMD-INT-002",
                    ctx.file,
                    node,
                    "explicit `any` disables static type checking in production code",
                );
            }
        }
        _ => {}
    }
}

fn is_empty_block(block: Node<'_>) -> bool {
    if block.kind() != "statement_block" {
        return false;
    }
    let mut cursor = block.walk();
    block
        .named_children(&mut cursor)
        .all(|child| child.kind() == "comment")
}

fn detect_empty_promise_catch(call: Node<'_>, source: &str) -> Option<&'static str> {
    let func = call.child_by_field_name("function")?;
    if func.kind() != "member_expression" {
        return None;
    }
    let prop = func.child_by_field_name("property")?;
    let prop_name = node_text(prop, source);
    let args = call.child_by_field_name("arguments")?;
    let mut cursor = args.walk();
    let named_args: Vec<Node<'_>> = args
        .named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect();

    if prop_name == "catch"
        && let Some(&handler) = named_args.first()
        && is_empty_callback(handler)
    {
        return Some("empty `.catch(() => {})` handler swallows promise rejection");
    }
    if prop_name == "then"
        && let Some(&on_reject) = named_args.get(1)
        && is_empty_callback(on_reject)
    {
        return Some("empty rejection callback in `.then(_, () => {})` swallows error");
    }
    None
}

fn is_empty_callback(node: Node<'_>) -> bool {
    if !matches!(
        node.kind(),
        "arrow_function" | "function_expression" | "function"
    ) {
        return false;
    }
    node.child_by_field_name("body").is_some_and(is_empty_block)
}

fn is_double_type_assertion(node: Node<'_>, source: &str) -> bool {
    let Some(first) = first_non_comment_named_child(node) else {
        return false;
    };
    let inner = unwrap_js_parens(first);
    if inner.kind() != "as_expression" {
        return false;
    }
    as_expression_target_text(inner, source).is_some_and(|t| matches!(t, "unknown" | "any"))
}

fn is_inside_double_assertion_middle(node: Node<'_>, source: &str) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if parent.kind() != "as_expression" {
        return false;
    }
    let mut cur = parent;
    while let Some(up) = cur.parent() {
        if up.kind() == "parenthesized_expression" {
            cur = up;
            continue;
        }
        return up.kind() == "as_expression" && is_double_type_assertion(up, source);
    }
    false
}

fn as_expression_target_text<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    let mut cursor = node.walk();
    let children: Vec<Node<'_>> = node
        .named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect();
    children.get(1).map(|target| node_text(*target, source))
}

fn unwrap_js_parens(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        let Some(inner) = first_non_comment_named_child(node) else {
            break;
        };
        node = inner;
    }
    node
}

fn check_rust_node(
    node: Node<'_>,
    source: &str,
    file: &str,
    in_diff: bool,
    added_lines: &BTreeSet<usize>,
    out: &mut ErrorCheckOutput,
) {
    match node.kind() {
        "let_declaration" => {
            if !in_diff || !node_touches_added_line(node, added_lines) {
                return;
            }
            if is_in_rust_cfg_test(node, source) {
                return;
            }
            let Some(pattern) = node.child_by_field_name("pattern") else {
                return;
            };
            let Some(value) = node.child_by_field_name("value") else {
                return;
            };
            let value = unwrap_rust_parens(value);
            if node_text(pattern, source).trim() == "_"
                && matches!(
                    value.kind(),
                    "call_expression"
                        | "method_call_expression"
                        | "await_expression"
                        | "try_expression"
                )
            {
                push_diag(
                    &mut out.diagnostics,
                    "RMD-INT-001",
                    file,
                    node,
                    "`let _ = ...` silently discards call result in production code",
                );
            }
        }
        "call_expression" => {
            let Some(func) = node.child_by_field_name("function") else {
                return;
            };
            if func.kind() != "field_expression" {
                return;
            }
            let Some(field) = func.child_by_field_name("field") else {
                return;
            };
            let method = node_text(field, source);
            if !matches!(method, "unwrap" | "expect") {
                return;
            }
            if is_in_rust_cfg_test(node, source) {
                return;
            }
            out.rust_unwrap_count += 1;
            if in_diff && node_touches_added_line(node, added_lines) {
                push_diag(
                    &mut out.diagnostics,
                    "RMD-INT-002",
                    file,
                    node,
                    &format!("production `.{method}()` can panic; propagate or handle explicitly"),
                );
            }
        }
        "macro_invocation" => {
            let Some(macro_node) = node.child_by_field_name("macro") else {
                return;
            };
            let macro_name = node_text(macro_node, source);
            let matched = match macro_name.rsplit("::").next().unwrap_or(macro_name) {
                "todo" => Some("todo!"),
                "unimplemented" => Some("unimplemented!"),
                "dbg" => Some("dbg!"),
                _ => None,
            };
            let Some(label) = matched else {
                return;
            };
            if is_in_rust_cfg_test(node, source) {
                return;
            }
            out.rust_unwrap_count += 1;
            if in_diff && node_touches_added_line(node, added_lines) {
                push_diag(
                    &mut out.diagnostics,
                    "RMD-INT-002",
                    file,
                    node,
                    &format!("production `{label}` macro left in non-test code"),
                );
            }
        }
        _ => {}
    }
}

pub(super) fn push_diag(
    diagnostics: &mut Vec<Diagnostic>,
    rule_id: &str,
    file: &str,
    node: Node<'_>,
    summary: &str,
) {
    if let Some(diag) = make_diag(rule_id, file, node, summary.to_owned()) {
        diagnostics.push(diag);
    }
}
