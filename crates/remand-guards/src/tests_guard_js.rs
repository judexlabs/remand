use remand_core::diagnostic::Diagnostic;
use tree_sitter::Node;

use crate::ast_util::{node_text, node_touches_added_line, walk_tree};
use crate::tests_guard::{
    TestCheckContext, TestCounts, is_suppressed_test_rule, parse_positive_int, push_diag,
};
use crate::tests_guard_js_expr::{is_inside_js_branch_in_test, is_js_tautology_call};

const JS_TEST_ROOTS: &[&str] = &[
    "test", "it", "describe", "suite", "bench", "context", "specify",
];
const JS_SKIP_MODS: &[&str] = &["skip", "only", "todo", "fixme"];
const JS_SKIP_ALIASES: &[&str] = &["xit", "xtest", "xdescribe", "fit", "ftest", "fdescribe"];
const JS_TEST_ALIASES: &[&str] = &["xit", "xtest", "fit", "ftest"];
const JS_TEST_CALL_MODS: &[&str] = &[
    "skip",
    "only",
    "concurrent",
    "serial",
    "fails",
    "fixme",
    "runIf",
    "skipIf",
];
const JS_DENO_ASSERTS: &[&str] = &[
    "assertEquals",
    "assertNotEquals",
    "assertStrictEquals",
    "assertThrows",
    "assertRejects",
    "assertMatch",
    "assertExists",
    "assertArrayIncludes",
    "assertObjectMatch",
    "assertAlmostEquals",
    "assertInstanceOf",
    "assertStringIncludes",
];

pub(super) fn count_js_tests(root: Node<'_>, source: &str) -> TestCounts {
    let mut counts = TestCounts::default();
    walk_tree(root, |node| {
        if node.kind() != "call_expression" {
            return;
        }
        if is_js_test_call(node, source) {
            counts.test_blocks += 1;
        }
        if is_js_assertion_call(node, source) {
            counts.assertions += 1;
        }
    });
    counts
}

pub(super) fn check_js_test_file(
    root: Node<'_>,
    ctx: &TestCheckContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let sup_004 = is_suppressed_test_rule("RMD-TST-004", ctx.lang, ctx.suppress_ts_rules);
    let sup_005 = is_suppressed_test_rule("RMD-TST-005", ctx.lang, ctx.suppress_ts_rules);
    let sup_int = is_suppressed_test_rule("RMD-INT-003", ctx.lang, ctx.suppress_ts_rules);

    walk_tree(root, |node| match node.kind() {
        "member_expression" => {
            if !node_touches_added_line(node, ctx.added_lines) {
                return;
            }
            if let Some(prop) = node.child_by_field_name("property")
                && let Some(obj) = node.child_by_field_name("object")
            {
                let prop_name = node_text(prop, ctx.source);
                if JS_SKIP_MODS.contains(&prop_name) && is_js_test_chain_root(obj, ctx.source) {
                    push_diag(
                        diagnostics,
                        "RMD-TST-001",
                        ctx.file,
                        node,
                        format!("skipped/focused test marker `.{prop_name}` is not allowed"),
                    );
                }
            }
        }
        "call_expression" => {
            check_js_call(node, ctx, sup_004, sup_005, sup_int, diagnostics);
        }
        "pair" if !sup_005 && node_touches_added_line(node, ctx.added_lines) => {
            check_js_flake_pair(node, ctx, diagnostics);
        }
        _ => {}
    });
}

fn check_js_call(
    node: Node<'_>,
    ctx: &TestCheckContext<'_>,
    sup_004: bool,
    sup_005: bool,
    sup_int: bool,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(func) = node.child_by_field_name("function") else {
        return;
    };
    let func_touched = node_touches_added_line(func, ctx.added_lines);

    if func.kind() == "identifier" {
        let name = node_text(func, ctx.source);
        if func_touched && JS_SKIP_ALIASES.contains(&name) {
            push_diag(
                diagnostics,
                "RMD-TST-001",
                ctx.file,
                func,
                format!("skipped/focused test alias `{name}` is not allowed"),
            );
        }
    }

    if is_js_test_call(node, ctx.source) {
        if node_touches_added_line(node, ctx.added_lines)
            && find_js_callback_arg(node).is_some_and(is_empty_statement_block_cb)
        {
            push_diag(
                diagnostics,
                "RMD-TST-003",
                ctx.file,
                node,
                "empty test body performs no verification".to_owned(),
            );
        }
        if !sup_005
            && let Some(timeout_node) = find_inflated_positional_timeout(node, ctx.source)
            && node_touches_added_line(timeout_node, ctx.added_lines)
        {
            push_diag(
                diagnostics,
                "RMD-TST-005",
                ctx.file,
                timeout_node,
                "inflated test timeout masks slow or flaky behavior".to_owned(),
            );
        }
    }

    if !sup_004 && func_touched && is_js_sleep_call(func, ctx.source) {
        push_diag(
            diagnostics,
            "RMD-TST-004",
            ctx.file,
            node,
            "fixed wall-clock sleep inside test code".to_owned(),
        );
    }

    if !sup_005 && func_touched && is_js_flake_call(func, ctx.source) {
        push_diag(
            diagnostics,
            "RMD-TST-005",
            ctx.file,
            node,
            "flake-masking retry or timeout override in test code".to_owned(),
        );
    }

    if is_js_tautology_call(node, ctx.source) && node_touches_added_line(node, ctx.added_lines) {
        push_diag(
            diagnostics,
            "RMD-TST-003",
            ctx.file,
            node,
            "tautological assertion always passes without verifying behavior".to_owned(),
        );
    }

    if !sup_int
        && is_js_assertion_call(node, ctx.source)
        && node_touches_added_line(node, ctx.added_lines)
        && is_inside_js_branch_in_test(node, ctx.source)
    {
        push_diag(
            diagnostics,
            "RMD-INT-003",
            ctx.file,
            node,
            "conditional assertion hidden inside a branch in test body".to_owned(),
        );
    }
}

fn check_js_flake_pair(
    pair: Node<'_>,
    ctx: &TestCheckContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(key_node) = pair.child_by_field_name("key") else {
        return;
    };
    let Some(val_node) = pair.child_by_field_name("value") else {
        return;
    };
    let key = node_text(key_node, ctx.source).trim_matches(|c| c == '"' || c == '\'');
    let val_text = node_text(val_node, ctx.source).trim();
    if !is_pair_in_test_config_call(pair, ctx.source) {
        return;
    }
    match key {
        "retry" | "retries" if val_text != "0" && val_text != "false" => {
            push_diag(
                diagnostics,
                "RMD-TST-005",
                ctx.file,
                pair,
                format!("test `{key}` option masks flaky failures"),
            );
        }
        "timeout" | "testTimeout" if parse_positive_int(val_text).is_some_and(|ms| ms > 10_000) => {
            push_diag(
                diagnostics,
                "RMD-TST-005",
                ctx.file,
                pair,
                format!("inflated test `{key}` ({val_text}ms) masks slow or flaky behavior"),
            );
        }
        _ => {}
    }
}

fn is_pair_in_test_config_call(pair: Node<'_>, source: &str) -> bool {
    let Some(obj) = pair.parent() else {
        return false;
    };
    if obj.kind() != "object" {
        return false;
    }
    let Some(args) = obj.parent() else {
        return false;
    };
    if args.kind() != "arguments" {
        return false;
    }
    let Some(call) = args.parent() else {
        return false;
    };
    if call.kind() != "call_expression" {
        return false;
    }
    let Some(func) = call.child_by_field_name("function") else {
        return false;
    };
    let ftext = node_text(func, source);
    is_js_test_chain_root(func, source)
        || matches!(
            ftext,
            "vi.setConfig" | "jest.setConfig" | "defineConfig" | "test.describe.configure"
        )
        || ftext.ends_with(".configure")
}

fn is_js_test_chain_root(node: Node<'_>, source: &str) -> bool {
    match node.kind() {
        "identifier" => JS_TEST_ROOTS.contains(&node_text(node, source)),
        "member_expression" => {
            let Some(obj) = node.child_by_field_name("object") else {
                return false;
            };
            let Some(prop) = node.child_by_field_name("property") else {
                return false;
            };
            if obj.kind() == "identifier"
                && node_text(obj, source) == "Deno"
                && node_text(prop, source) == "test"
            {
                return true;
            }
            is_js_test_chain_root(obj, source)
        }
        "call_expression" => node
            .child_by_field_name("function")
            .is_some_and(|func| is_js_test_chain_root(func, source)),
        _ => false,
    }
}

pub(super) fn is_js_test_call(call: Node<'_>, source: &str) -> bool {
    if find_js_callback_arg(call).is_none() {
        return false;
    }
    let Some(func) = call.child_by_field_name("function") else {
        return false;
    };
    match func.kind() {
        "identifier" => {
            let name = node_text(func, source);
            matches!(name, "test" | "it") || JS_TEST_ALIASES.contains(&name)
        }
        "member_expression" => {
            let Some(obj) = func.child_by_field_name("object") else {
                return false;
            };
            let Some(prop) = func.child_by_field_name("property") else {
                return false;
            };
            let prop_name = node_text(prop, source);
            if obj.kind() == "identifier" && node_text(obj, source) == "Deno" && prop_name == "test"
            {
                return true;
            }
            JS_TEST_CALL_MODS.contains(&prop_name)
                && matches!(root_ident(obj, source), Some("test" | "it"))
        }
        "call_expression" => {
            let Some(inner_func) = func.child_by_field_name("function") else {
                return false;
            };
            inner_func.kind() == "member_expression"
                && inner_func
                    .child_by_field_name("property")
                    .is_some_and(|p| matches!(node_text(p, source), "each" | "skipIf" | "runIf"))
                && inner_func
                    .child_by_field_name("object")
                    .is_some_and(|o| matches!(root_ident(o, source), Some("test" | "it")))
        }
        _ => false,
    }
}

fn root_ident<'a>(mut node: Node<'_>, source: &'a str) -> Option<&'a str> {
    loop {
        match node.kind() {
            "identifier" => return Some(node_text(node, source)),
            "member_expression" => node = node.child_by_field_name("object")?,
            "call_expression" => node = node.child_by_field_name("function")?,
            _ => return None,
        }
    }
}

fn find_js_callback_arg(call: Node<'_>) -> Option<Node<'_>> {
    let args = call.child_by_field_name("arguments")?;
    let mut cursor = args.walk();
    args.named_children(&mut cursor).find(|arg| {
        matches!(
            arg.kind(),
            "arrow_function" | "function_expression" | "function"
        )
    })
}

fn is_empty_statement_block_cb(cb: Node<'_>) -> bool {
    let Some(body) = cb.child_by_field_name("body") else {
        return false;
    };
    if body.kind() != "statement_block" {
        return false;
    }
    let mut cursor = body.walk();
    body.named_children(&mut cursor)
        .all(|child| child.kind() == "comment")
}

fn find_inflated_positional_timeout<'a>(call: Node<'a>, source: &str) -> Option<Node<'a>> {
    let args = call.child_by_field_name("arguments")?;
    let mut cursor = args.walk();
    let named: Vec<Node<'a>> = args
        .named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect();
    let candidate = named.get(2).copied()?;
    if candidate.kind() == "number"
        && parse_positive_int(node_text(candidate, source)).is_some_and(|ms| ms > 10_000)
    {
        return Some(candidate);
    }
    None
}

fn is_js_sleep_call(func: Node<'_>, source: &str) -> bool {
    match func.kind() {
        "identifier" => node_text(func, source) == "setTimeout",
        "member_expression" => {
            let Some(obj) = func.child_by_field_name("object") else {
                return false;
            };
            let Some(prop) = func.child_by_field_name("property") else {
                return false;
            };
            let obj_text = node_text(obj, source);
            let prop_text = node_text(prop, source);
            (prop_text == "setTimeout"
                && matches!(obj_text, "globalThis" | "window" | "global" | "timers"))
                || (obj_text == "Bun" && prop_text == "sleep")
                || prop_text == "waitForTimeout"
        }
        _ => false,
    }
}

fn is_js_flake_call(func: Node<'_>, source: &str) -> bool {
    matches!(
        node_text(func, source),
        "test.setTimeout" | "jest.setTimeout" | "jest.retryTimes" | "this.timeout" | "this.retries"
    )
}

fn is_js_assertion_call(call: Node<'_>, source: &str) -> bool {
    let Some(func) = call.child_by_field_name("function") else {
        return false;
    };
    match func.kind() {
        "identifier" => {
            let name = node_text(func, source);
            name == "expect" || name == "assert" || JS_DENO_ASSERTS.contains(&name)
        }
        "member_expression" => {
            let Some(obj) = func.child_by_field_name("object") else {
                return false;
            };
            let Some(prop) = func.child_by_field_name("property") else {
                return false;
            };
            let obj_text = node_text(obj, source);
            let prop_text = node_text(prop, source);
            (obj_text == "expect"
                && matches!(prop_text, "soft" | "poll" | "assertions" | "hasAssertions"))
                || obj_text == "assert"
        }
        _ => false,
    }
}
