use std::collections::HashSet;

use remand_core::diagnostic::Diagnostic;
use tree_sitter::Node;

use crate::ast_util::{node_text, node_touches_added_line, walk_tree};
use crate::tests_guard::{TestCheckContext, TestCounts, normalize_literal, push_diag};

const GO_ASSERT_PKGS: &[&str] = &["assert", "require", "is"];
const GO_TEST_FAIL_METHODS: &[&str] = &["Error", "Errorf", "Fatal", "Fatalf", "Fail", "FailNow"];
const GO_SKIP_METHODS: &[&str] = &["Skip", "Skipf", "SkipNow"];

#[derive(Clone, Copy)]
enum GoAssertKind {
    TestingMethod,
    AssertPkg,
}

pub(super) fn count_go_tests(root: Node<'_>, source: &str) -> TestCounts {
    let mut counts = TestCounts::default();
    walk_tree(root, |node| match node.kind() {
        "function_declaration" if is_go_test_fn(node, source) => counts.test_blocks += 1,
        "call_expression" => {
            if is_go_subtest_call(node, source) {
                counts.test_blocks += 1;
            }
            if is_go_assertion_call(node, source).is_some() {
                counts.assertions += 1;
            }
        }
        _ => {}
    });
    counts
}

pub(super) fn check_go_test_file(
    root: Node<'_>,
    ctx: &TestCheckContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let time_aliases = collect_go_time_aliases(root, ctx.source);
    walk_tree(root, |node| match node.kind() {
        "function_declaration" if is_go_test_fn(node, ctx.source) => {
            if node_touches_added_line(node, ctx.added_lines)
                && node
                    .child_by_field_name("body")
                    .is_some_and(is_empty_go_block)
            {
                push_diag(
                    diagnostics,
                    "RMD-TST-003",
                    ctx.file,
                    node,
                    "empty Go test body performs no verification".to_owned(),
                );
            }
        }
        "call_expression" => {
            let Some(func) = node.child_by_field_name("function") else {
                return;
            };
            let func_touched = node_touches_added_line(func, ctx.added_lines);
            if func_touched && is_go_skip_call(func, ctx.source) {
                push_diag(
                    diagnostics,
                    "RMD-TST-001",
                    ctx.file,
                    node,
                    "Go `t.Skip*` marker skips test execution".to_owned(),
                );
            }
            if func_touched && is_go_sleep_call(func, ctx.source, &time_aliases) {
                push_diag(
                    diagnostics,
                    "RMD-TST-004",
                    ctx.file,
                    node,
                    "fixed wall-clock `time.Sleep` inside Go test code".to_owned(),
                );
            }
            if func_touched && is_go_flaky_call(func, ctx.source) {
                push_diag(
                    diagnostics,
                    "RMD-TST-005",
                    ctx.file,
                    node,
                    "flake-masking retry call inside Go test code".to_owned(),
                );
            }
            if node_touches_added_line(node, ctx.added_lines) {
                if is_go_tautology_call(node, ctx.source) {
                    push_diag(
                        diagnostics,
                        "RMD-TST-003",
                        ctx.file,
                        node,
                        "tautological Go assertion always passes".to_owned(),
                    );
                }
                if let Some(kind) = is_go_assertion_call(node, ctx.source)
                    && is_inside_go_branch_in_test(node, kind, ctx.source)
                {
                    push_diag(
                        diagnostics,
                        "RMD-INT-003",
                        ctx.file,
                        node,
                        "conditional assertion hidden inside branch/switch in Go test body"
                            .to_owned(),
                    );
                }
            }
        }
        _ => {}
    });
}

fn is_go_test_fn(func: Node<'_>, source: &str) -> bool {
    let Some(name_node) = func.child_by_field_name("name") else {
        return false;
    };
    let name = node_text(name_node, source);
    if name == "TestMain" {
        return false;
    }
    name.starts_with("Test")
        || name.starts_with("Benchmark")
        || name.starts_with("Fuzz")
        || name.starts_with("Example")
}

fn is_go_subtest_call(call: Node<'_>, source: &str) -> bool {
    let Some(func) = call.child_by_field_name("function") else {
        return false;
    };
    let Some((recv, field)) = go_selector_parts(func, source) else {
        return false;
    };
    if field != "Run" || !is_enclosing_go_testing_param(func, recv, source) {
        return false;
    }
    go_call_args(call)
        .into_iter()
        .any(|arg| arg.kind() == "func_literal")
}

fn is_empty_go_block(block: Node<'_>) -> bool {
    let mut cursor = block.walk();
    block
        .named_children(&mut cursor)
        .all(|child| child.kind() == "comment")
}

fn is_go_skip_call(func: Node<'_>, source: &str) -> bool {
    let Some((recv, field)) = go_selector_parts(func, source) else {
        return false;
    };
    GO_SKIP_METHODS.contains(&field) && is_enclosing_go_testing_param(func, recv, source)
}

fn is_go_assertion_call(call: Node<'_>, source: &str) -> Option<GoAssertKind> {
    let func = call.child_by_field_name("function")?;
    let (recv, field) = go_selector_parts(func, source)?;
    if GO_ASSERT_PKGS.contains(&recv) {
        return Some(GoAssertKind::AssertPkg);
    }
    if GO_TEST_FAIL_METHODS.contains(&field) && is_enclosing_go_testing_param(func, recv, source) {
        return Some(GoAssertKind::TestingMethod);
    }
    None
}

fn is_go_tautology_call(call: Node<'_>, source: &str) -> bool {
    let Some(func) = call.child_by_field_name("function") else {
        return false;
    };
    let Some((recv, field)) = go_selector_parts(func, source) else {
        return false;
    };
    if !matches!(recv, "assert" | "require") {
        return false;
    }
    let args = go_call_args(call);
    match field {
        "True" | "Truef" => args.get(1).is_some_and(|a| a.kind() == "true"),
        "False" | "Falsef" => args.get(1).is_some_and(|a| a.kind() == "false"),
        "Nil" | "Nilf" => args.get(1).is_some_and(|a| a.kind() == "nil"),
        "Equal" | "Equalf" | "EqualValues" if args.len() >= 3 => {
            go_same_pure_expr(args[1], args[2], source)
        }
        _ => false,
    }
}

fn go_same_pure_expr(a: Node<'_>, b: Node<'_>, source: &str) -> bool {
    let pure = |n: Node<'_>| {
        matches!(
            n.kind(),
            "true"
                | "false"
                | "nil"
                | "int_literal"
                | "float_literal"
                | "interpreted_string_literal"
                | "raw_string_literal"
                | "identifier"
                | "selector_expression"
        )
    };
    pure(a)
        && pure(b)
        && normalize_literal(node_text(a, source)) == normalize_literal(node_text(b, source))
}

fn collect_go_time_aliases(root: Node<'_>, source: &str) -> HashSet<String> {
    let mut aliases = HashSet::new();
    aliases.insert("time".to_owned());
    walk_tree(root, |node| {
        if node.kind() != "import_spec" {
            return;
        }
        let Some(path_node) = node.child_by_field_name("path") else {
            return;
        };
        if node_text(path_node, source).trim_matches('"') == "time"
            && let Some(name_node) = node.child_by_field_name("name")
        {
            aliases.insert(node_text(name_node, source).to_owned());
        }
    });
    aliases
}

fn is_go_sleep_call(func: Node<'_>, source: &str, time_aliases: &HashSet<String>) -> bool {
    go_selector_parts(func, source)
        .is_some_and(|(recv, field)| field == "Sleep" && time_aliases.contains(recv))
}

fn is_go_flaky_call(func: Node<'_>, source: &str) -> bool {
    go_selector_parts(func, source).is_some_and(|(recv, _)| recv == "flaky")
}

fn is_inside_go_branch_in_test(node: Node<'_>, kind: GoAssertKind, source: &str) -> bool {
    let mut if_depth = 0usize;
    let mut saw_switch = false;
    let mut cur = node.parent();
    while let Some(current) = cur {
        match current.kind() {
            "if_statement" => {
                let is_else_if = current.parent().is_some_and(|parent| {
                    parent.kind() == "if_statement"
                        && parent
                            .child_by_field_name("alternative")
                            .is_some_and(|alt| alt.id() == current.id())
                });
                if !is_else_if {
                    if_depth += 1;
                }
            }
            "expression_switch_statement" | "type_switch_statement" | "select_statement" => {
                saw_switch = true;
            }
            "function_declaration" if is_go_test_fn(current, source) => {
                return match kind {
                    GoAssertKind::AssertPkg => saw_switch || if_depth >= 1,
                    GoAssertKind::TestingMethod => saw_switch || if_depth >= 2,
                };
            }
            "func_literal" => {
                if let Some(args) = current.parent()
                    && args.kind() == "argument_list"
                    && let Some(call) = args.parent()
                    && call.kind() == "call_expression"
                    && is_go_subtest_call(call, source)
                {
                    return match kind {
                        GoAssertKind::AssertPkg => saw_switch || if_depth >= 1,
                        GoAssertKind::TestingMethod => saw_switch || if_depth >= 2,
                    };
                }
            }
            _ => {}
        }
        cur = current.parent();
    }
    false
}

fn go_selector_parts<'a>(func: Node<'_>, source: &'a str) -> Option<(&'a str, &'a str)> {
    if func.kind() != "selector_expression" {
        return None;
    }
    let operand = func.child_by_field_name("operand")?;
    let field = func.child_by_field_name("field")?;
    Some((node_text(operand, source), node_text(field, source)))
}

fn go_call_args(call: Node<'_>) -> Vec<Node<'_>> {
    let Some(args) = call.child_by_field_name("arguments") else {
        return Vec::new();
    };
    let mut cursor = args.walk();
    args.named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect()
}

fn is_enclosing_go_testing_param(node: Node<'_>, ident: &str, source: &str) -> bool {
    let mut cur = node.parent();
    while let Some(current) = cur {
        if matches!(current.kind(), "function_declaration" | "func_literal")
            && let Some(params) = current.child_by_field_name("parameters")
        {
            let mut cursor = params.walk();
            for param in params.named_children(&mut cursor) {
                if param.kind() != "parameter_declaration" {
                    continue;
                }
                let Some(ty) = param.child_by_field_name("type") else {
                    continue;
                };
                if matches!(
                    node_text(ty, source),
                    "*testing.T" | "*testing.B" | "*testing.F" | "testing.TB"
                ) {
                    let mut pcur = param.walk();
                    for name in param.children_by_field_name("name", &mut pcur) {
                        if node_text(name, source) == ident {
                            return true;
                        }
                    }
                }
            }
        }
        cur = current.parent();
    }
    false
}
