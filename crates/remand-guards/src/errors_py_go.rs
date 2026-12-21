use remand_core::diagnostic::Diagnostic;
use tree_sitter::Node;

use crate::ast_util::{first_non_comment_named_child, node_text};
use crate::errors::push_diag;

pub(super) fn check_python_node(
    node: Node<'_>,
    source: &str,
    file: &str,
    is_pyi: bool,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match node.kind() {
        "except_clause" => {
            if is_bare_python_except(node) {
                push_diag(
                    diagnostics,
                    "RMD-INT-001",
                    file,
                    node,
                    "bare `except:` swallows all exceptions",
                );
            } else if is_noop_python_except(node) {
                push_diag(
                    diagnostics,
                    "RMD-INT-001",
                    file,
                    node,
                    "`except` handler with only `pass` or `...` silently swallows exceptions",
                );
            }
        }
        "raise_statement" => {
            if is_raise_not_implemented(node, source) {
                push_diag(
                    diagnostics,
                    "RMD-INT-002",
                    file,
                    node,
                    "production `raise NotImplementedError` stub left unimplemented",
                );
            }
        }
        "function_definition"
            if !is_pyi
                && !is_allowed_python_stub(node, source)
                && is_ellipsis_only_function(node) =>
        {
            push_diag(
                diagnostics,
                "RMD-INT-002",
                file,
                node,
                "production function body is an ellipsis (`...`) stub",
            );
        }
        _ => {}
    }
}

fn is_bare_python_except(except: Node<'_>) -> bool {
    let mut cursor = except.walk();
    let mut found_block = false;
    for child in except.named_children(&mut cursor) {
        if child.kind() == "comment" {
            continue;
        }
        if child.kind() == "block" {
            found_block = true;
            break;
        }
        return false;
    }
    found_block
}

fn is_noop_python_except(except: Node<'_>) -> bool {
    let mut cursor = except.walk();
    let Some(block) = except
        .named_children(&mut cursor)
        .find(|child| child.kind() == "block")
    else {
        return false;
    };
    let mut body_cursor = block.walk();
    let stmts: Vec<Node<'_>> = block
        .named_children(&mut body_cursor)
        .filter(|child| child.kind() != "comment")
        .collect();
    !stmts.is_empty() && stmts.into_iter().all(is_pass_or_ellipsis)
}

fn is_pass_or_ellipsis(stmt: Node<'_>) -> bool {
    if stmt.kind() == "pass_statement" {
        return true;
    }
    stmt.kind() == "expression_statement"
        && stmt
            .named_child(0)
            .is_some_and(|inner| inner.kind() == "ellipsis")
}

fn is_raise_not_implemented(raise_node: Node<'_>, source: &str) -> bool {
    let Some(expr) = first_non_comment_named_child(raise_node) else {
        return false;
    };
    let target = match expr.kind() {
        "call" => match expr.child_by_field_name("function") {
            Some(func) => func,
            None => return false,
        },
        _ => expr,
    };
    let text = node_text(target, source);
    text == "NotImplementedError" || text.ends_with(".NotImplementedError")
}

fn is_ellipsis_only_function(func: Node<'_>) -> bool {
    let Some(body) = func.child_by_field_name("body") else {
        return false;
    };
    let mut cursor = body.walk();
    let mut stmts: Vec<Node<'_>> = body
        .named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect();
    if stmts.len() >= 2
        && stmts[0].kind() == "expression_statement"
        && stmts[0]
            .named_child(0)
            .is_some_and(|c| c.kind() == "string")
    {
        stmts.remove(0);
    }
    stmts.len() == 1
        && stmts[0].kind() == "expression_statement"
        && stmts[0]
            .named_child(0)
            .is_some_and(|inner| inner.kind() == "ellipsis")
}

fn is_allowed_python_stub(func: Node<'_>, source: &str) -> bool {
    if let Some(parent) = func.parent()
        && parent.kind() == "decorated_definition"
    {
        let mut cursor = parent.walk();
        for child in parent.named_children(&mut cursor) {
            if child.kind() == "decorator" {
                let text = node_text(child, source);
                if text.contains("abstractmethod") || text.contains("overload") {
                    return true;
                }
            }
        }
    }
    let mut cur = func.parent();
    while let Some(node) = cur {
        if node.kind() == "class_definition"
            && let Some(supers) = node.child_by_field_name("superclasses")
            && node_text(supers, source).contains("Protocol")
        {
            return true;
        }
        cur = node.parent();
    }
    false
}

pub(super) fn check_go_node(
    node: Node<'_>,
    source: &str,
    file: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if node.kind() != "assignment_statement" {
        return;
    }
    let Some(left) = node.child_by_field_name("left") else {
        return;
    };
    let Some(right) = node.child_by_field_name("right") else {
        return;
    };
    let mut lcur = left.walk();
    let mut rcur = right.walk();
    let lhs: Vec<Node<'_>> = left.named_children(&mut lcur).collect();
    let rhs: Vec<Node<'_>> = right.named_children(&mut rcur).collect();
    for (l_node, r_node) in lhs.into_iter().zip(rhs) {
        if l_node.kind() == "identifier"
            && node_text(l_node, source) == "_"
            && r_node.kind() == "identifier"
            && is_go_err_ident(node_text(r_node, source))
        {
            push_diag(
                diagnostics,
                "RMD-INT-001",
                file,
                node,
                "`_ = err` silently discards an error in Go production code",
            );
        }
    }
}

fn is_go_err_ident(name: &str) -> bool {
    if name == "err" || name.ends_with("Err") {
        return true;
    }
    name.strip_prefix("err")
        .and_then(|rest| rest.chars().next())
        .is_some_and(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
}
