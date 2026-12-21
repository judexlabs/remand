use tree_sitter::Node;

use crate::ast_util::{first_non_comment_named_child, node_text};
use crate::tests_guard::normalize_literal;
use crate::tests_guard_js::is_js_test_call;

pub(super) fn is_js_tautology_call(call: Node<'_>, source: &str) -> bool {
    let Some(func) = call.child_by_field_name("function") else {
        return false;
    };
    if func.kind() == "identifier" && node_text(func, source) == "assert" {
        return first_call_arg(call).is_some_and(|arg| is_js_always_truthy(arg, source));
    }
    if func.kind() != "member_expression" {
        return false;
    }
    let Some(obj) = func.child_by_field_name("object") else {
        return false;
    };
    let Some(prop) = func.child_by_field_name("property") else {
        return false;
    };
    let matcher = node_text(prop, source);
    if node_text(obj, source) == "assert" {
        let args = call_args(call);
        return match matcher {
            "ok" => args
                .first()
                .is_some_and(|a| is_js_always_truthy(*a, source)),
            "equal" | "strictEqual" | "deepEqual" | "deepStrictEqual" => {
                args.len() >= 2 && js_same_pure_expr(args[0], args[1], source)
            }
            _ => false,
        };
    }

    let (expect_call, negated) = unwrap_expect_receiver(obj, source);
    let Some(expect_node) = expect_call else {
        return false;
    };
    let Some(actual) = first_call_arg(expect_node) else {
        return false;
    };
    let actual = unwrap_js_parens(actual);
    let matcher_args = call_args(call);
    match matcher {
        "toBe" | "toEqual" | "toStrictEqual" | "toMatchObject" => {
            let Some(expected) = matcher_args.first().map(|n| unwrap_js_parens(*n)) else {
                return false;
            };
            if negated {
                let a = node_text(actual, source);
                let e = node_text(expected, source);
                (a == "true" && e == "false") || (a == "false" && e == "true")
            } else {
                js_same_pure_expr(actual, expected, source)
            }
        }
        "toBeTruthy" if !negated => is_js_always_truthy(actual, source),
        "toBeFalsy" if !negated => {
            matches!(node_text(actual, source), "false" | "null" | "undefined")
        }
        "toBeNull" if !negated => node_text(actual, source) == "null",
        "toBeUndefined" if !negated => node_text(actual, source) == "undefined",
        "toBeDefined" if !negated => is_js_literal(actual),
        _ => false,
    }
}

fn unwrap_expect_receiver<'a>(node: Node<'a>, source: &str) -> (Option<Node<'a>>, bool) {
    let mut cur = node;
    let mut negated = false;
    if cur.kind() == "member_expression"
        && cur
            .child_by_field_name("property")
            .is_some_and(|p| node_text(p, source) == "not")
        && let Some(inner) = cur.child_by_field_name("object")
    {
        negated = true;
        cur = inner;
    }
    if cur.kind() == "call_expression"
        && cur
            .child_by_field_name("function")
            .is_some_and(|f| matches!(node_text(f, source), "expect" | "expect.soft"))
    {
        return (Some(cur), negated);
    }
    (None, negated)
}

fn call_args(call: Node<'_>) -> Vec<Node<'_>> {
    let Some(args) = call.child_by_field_name("arguments") else {
        return Vec::new();
    };
    let mut cursor = args.walk();
    args.named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect()
}

fn first_call_arg(call: Node<'_>) -> Option<Node<'_>> {
    call_args(call).into_iter().next()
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

fn is_js_literal(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "true" | "false" | "number" | "string" | "null" | "undefined" | "template_string"
    )
}

fn is_js_always_truthy(node: Node<'_>, source: &str) -> bool {
    let node = unwrap_js_parens(node);
    if node.kind() == "true" {
        return true;
    }
    if node.kind() == "binary_expression"
        && let (Some(left), Some(op), Some(right)) = (
            node.child_by_field_name("left"),
            node.child_by_field_name("operator"),
            node.child_by_field_name("right"),
        )
        && matches!(node_text(op, source), "===" | "==" | "<=" | ">=")
    {
        return js_same_pure_expr(left, right, source);
    }
    false
}

fn js_same_pure_expr(a: Node<'_>, b: Node<'_>, source: &str) -> bool {
    let a = unwrap_js_parens(a);
    let b = unwrap_js_parens(b);
    let pure_a = is_js_literal(a) || matches!(a.kind(), "identifier" | "member_expression");
    let pure_b = is_js_literal(b) || matches!(b.kind(), "identifier" | "member_expression");
    if !pure_a || !pure_b {
        return false;
    }
    normalize_literal(node_text(a, source)) == normalize_literal(node_text(b, source))
}

pub(super) fn is_inside_js_branch_in_test(node: Node<'_>, source: &str) -> bool {
    let mut saw_branch = false;
    let mut cur = node.parent();
    while let Some(current) = cur {
        match current.kind() {
            "if_statement" | "switch_statement" | "catch_clause" | "ternary_expression" => {
                saw_branch = true;
            }
            "binary_expression"
                if current
                    .child_by_field_name("operator")
                    .is_some_and(|op| matches!(node_text(op, source), "&&" | "||" | "??")) =>
            {
                saw_branch = true;
            }
            "arrow_function" | "function_expression" | "function" => {
                if let Some(args) = current.parent()
                    && args.kind() == "arguments"
                    && let Some(call) = args.parent()
                    && call.kind() == "call_expression"
                    && is_js_test_call(call, source)
                {
                    return saw_branch;
                }
            }
            _ => {}
        }
        cur = current.parent();
    }
    false
}
