use std::collections::{HashMap, HashSet};

use remand_core::diagnostic::Diagnostic;
use tree_sitter::Node;

use crate::ast_util::{node_text, node_touches_added_line, walk_tree};
use crate::tests_guard::{
    TestCheckContext, TestCounts, normalize_literal, parse_positive_int, push_diag,
};

const PY_SLEEP_MODULES: &[&str] = &["time", "asyncio", "trio", "anyio", "gevent"];

pub(super) fn count_python_tests(root: Node<'_>, source: &str) -> TestCounts {
    let mut counts = TestCounts::default();
    walk_tree(root, |node| match node.kind() {
        "function_definition" if is_python_test_fn(node, source) => counts.test_blocks += 1,
        "assert_statement" => counts.assertions += 1,
        "call" if is_python_assertion_call(node, source) => counts.assertions += 1,
        _ => {}
    });
    counts
}

pub(super) fn check_python_test_file(
    root: Node<'_>,
    ctx: &TestCheckContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let (sleep_mods, sleep_fns) = collect_python_sleep_imports(root, ctx.source);
    walk_tree(root, |node| match node.kind() {
        "decorator" if node_touches_added_line(node, ctx.added_lines) => {
            check_python_decorator(node, ctx, diagnostics);
        }
        "function_definition" if is_python_test_fn(node, ctx.source) => {
            if node_touches_added_line(node, ctx.added_lines) && is_empty_python_test_body(node) {
                push_diag(
                    diagnostics,
                    "RMD-TST-003",
                    ctx.file,
                    node,
                    "empty Python test body performs no verification".to_owned(),
                );
            }
        }
        "assert_statement" if node_touches_added_line(node, ctx.added_lines) => {
            if is_python_tautology_assert(node, ctx.source) {
                push_diag(
                    diagnostics,
                    "RMD-TST-003",
                    ctx.file,
                    node,
                    "tautological Python `assert` always passes".to_owned(),
                );
            }
            if is_inside_python_branch_in_test(node, ctx.source) {
                push_diag(
                    diagnostics,
                    "RMD-INT-003",
                    ctx.file,
                    node,
                    "conditional assertion hidden inside branch/except in test body".to_owned(),
                );
            }
        }
        "call" => {
            let Some(func) = node.child_by_field_name("function") else {
                return;
            };
            let func_touched = node_touches_added_line(func, ctx.added_lines);
            if func_touched && is_python_skip_call(func, ctx.source) {
                push_diag(
                    diagnostics,
                    "RMD-TST-001",
                    ctx.file,
                    node,
                    "runtime skip/xfail call disables test verification".to_owned(),
                );
            }
            if func_touched && is_python_sleep_call(func, ctx.source, &sleep_mods, &sleep_fns) {
                push_diag(
                    diagnostics,
                    "RMD-TST-004",
                    ctx.file,
                    node,
                    "fixed wall-clock sleep inside Python test code".to_owned(),
                );
            }
            if node_touches_added_line(node, ctx.added_lines) {
                if is_python_tautology_call(node, ctx.source) {
                    push_diag(
                        diagnostics,
                        "RMD-TST-003",
                        ctx.file,
                        node,
                        "tautological Python unittest assertion always passes".to_owned(),
                    );
                }
                if is_python_assertion_call(node, ctx.source)
                    && is_inside_python_branch_in_test(node, ctx.source)
                {
                    push_diag(
                        diagnostics,
                        "RMD-INT-003",
                        ctx.file,
                        node,
                        "conditional assertion hidden inside branch/except in test body".to_owned(),
                    );
                }
            }
        }
        _ => {}
    });
}

fn check_python_decorator(
    node: Node<'_>,
    ctx: &TestCheckContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let raw = node_text(node, ctx.source).trim();
    let body = raw.strip_prefix('@').unwrap_or(raw).trim();
    let target = body.split('(').next().unwrap_or(body).trim();
    if matches!(
        target,
        "pytest.mark.skip"
            | "pytest.mark.skipif"
            | "pytest.mark.xfail"
            | "mark.skip"
            | "mark.skipif"
            | "mark.xfail"
            | "unittest.skip"
            | "unittest.skipIf"
            | "unittest.skipUnless"
            | "unittest.expectedFailure"
            | "skip"
            | "skipIf"
            | "skipUnless"
    ) {
        push_diag(
            diagnostics,
            "RMD-TST-001",
            ctx.file,
            node,
            format!("Python skip/xfail decorator `@{target}` is not allowed"),
        );
        return;
    }
    if matches!(
        target,
        "pytest.mark.flaky" | "mark.flaky" | "flaky" | "pytest.mark.reruns" | "retry"
    ) {
        push_diag(
            diagnostics,
            "RMD-TST-005",
            ctx.file,
            node,
            format!("Python flake-masking decorator `@{target}` is not allowed"),
        );
        return;
    }
    let args_str = body
        .split_once('(')
        .and_then(|(_, rest)| rest.rsplit_once(')'))
        .map(|(inner, _)| inner)
        .unwrap_or("");
    if target.starts_with("pytest.mark.") && has_nonzero_kwarg(args_str, "reruns") {
        push_diag(
            diagnostics,
            "RMD-TST-005",
            ctx.file,
            node,
            "Python `reruns=` option masks flaky test failures".to_owned(),
        );
    } else if target == "pytest.mark.timeout"
        && extract_pytest_timeout(args_str).is_some_and(|s| s > 10)
    {
        push_diag(
            diagnostics,
            "RMD-TST-005",
            ctx.file,
            node,
            "inflated Python pytest timeout masks slow or flaky tests".to_owned(),
        );
    }
}

fn has_nonzero_kwarg(args_str: &str, key: &str) -> bool {
    for part in args_str.split(',') {
        if let Some((k, v)) = part.split_once('=')
            && k.trim() == key
            && v.trim() != "0"
        {
            return true;
        }
    }
    false
}

fn extract_pytest_timeout(args_str: &str) -> Option<u64> {
    for (idx, part) in args_str.split(',').enumerate() {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == "timeout" {
                return parse_positive_int(v);
            }
        } else if idx == 0 {
            return parse_positive_int(trimmed);
        }
    }
    None
}

fn is_python_test_fn(func: Node<'_>, source: &str) -> bool {
    func.child_by_field_name("name").is_some_and(|name| {
        let text = node_text(name, source);
        text == "test" || text.starts_with("test_")
    })
}

fn is_empty_python_test_body(func: Node<'_>) -> bool {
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
    stmts.is_empty()
        || stmts.into_iter().all(|stmt| {
            stmt.kind() == "pass_statement"
                || (stmt.kind() == "expression_statement"
                    && stmt
                        .named_child(0)
                        .is_some_and(|inner| matches!(inner.kind(), "ellipsis" | "string")))
        })
}

fn is_python_assertion_call(call: Node<'_>, source: &str) -> bool {
    let Some(func) = call.child_by_field_name("function") else {
        return false;
    };
    let text = node_text(func, source);
    text.strip_prefix("self.assert")
        .and_then(|rest| rest.chars().next())
        .is_some_and(|ch| ch.is_ascii_uppercase())
        || matches!(
            text,
            "self.fail" | "pytest.raises" | "pytest.warns" | "pytest.fail"
        )
}

fn is_python_skip_call(func: Node<'_>, source: &str) -> bool {
    matches!(
        node_text(func, source),
        "pytest.skip" | "pytest.xfail" | "self.skipTest" | "unittest.SkipTest"
    )
}

fn collect_python_sleep_imports(
    root: Node<'_>,
    source: &str,
) -> (HashMap<String, String>, HashSet<String>) {
    let mut modules = HashMap::new();
    let mut fns = HashSet::new();
    for &m in PY_SLEEP_MODULES {
        modules.insert(m.to_owned(), m.to_owned());
    }
    walk_tree(root, |node| match node.kind() {
        "import_statement" => {
            if let Some(rest) = node_text(node, source).strip_prefix("import ") {
                for item in rest.split(',') {
                    let parts: Vec<&str> = item.split_whitespace().collect();
                    if parts.len() == 3 && parts[1] == "as" && PY_SLEEP_MODULES.contains(&parts[0])
                    {
                        modules.insert(parts[2].to_owned(), parts[0].to_owned());
                    }
                }
            }
        }
        "import_from_statement" => {
            if let Some((from_part, imp_part)) = node_text(node, source).split_once(" import ") {
                let module = from_part.trim_start_matches("from ").trim();
                let cleaned = imp_part.trim().trim_matches(|c| c == '(' || c == ')');
                if PY_SLEEP_MODULES.contains(&module) {
                    for item in cleaned.split(',') {
                        let parts: Vec<&str> = item.split_whitespace().collect();
                        if parts.first() == Some(&"sleep") {
                            let name = if parts.len() == 3 && parts[1] == "as" {
                                parts[2]
                            } else {
                                "sleep"
                            };
                            fns.insert(name.to_owned());
                        }
                    }
                }
            }
        }
        _ => {}
    });
    (modules, fns)
}

fn is_python_sleep_call(
    func: Node<'_>,
    source: &str,
    modules: &HashMap<String, String>,
    fns: &HashSet<String>,
) -> bool {
    let text = node_text(func, source);
    if fns.contains(text) {
        return true;
    }
    text.rsplit_once('.')
        .is_some_and(|(obj, attr)| attr == "sleep" && modules.contains_key(obj))
}

fn is_python_tautology_assert(node: Node<'_>, source: &str) -> bool {
    let mut cursor = node.walk();
    let Some(cond) = node
        .named_children(&mut cursor)
        .find(|child| child.kind() != "comment")
    else {
        return false;
    };
    is_python_always_truthy(cond, source)
}

fn is_python_always_truthy(node: Node<'_>, source: &str) -> bool {
    match node.kind() {
        "true" => true,
        "parenthesized_expression" => node
            .named_child(0)
            .is_some_and(|inner| is_python_always_truthy(inner, source)),
        "not_operator" => node
            .child_by_field_name("argument")
            .is_some_and(|arg| arg.kind() == "false"),
        "boolean_operator" => {
            node.child_by_field_name("operator")
                .is_some_and(|op| node_text(op, source) == "or")
                && (node
                    .child_by_field_name("left")
                    .is_some_and(|l| is_python_always_truthy(l, source))
                    || node
                        .child_by_field_name("right")
                        .is_some_and(|r| is_python_always_truthy(r, source)))
        }
        "comparison_operator" => {
            let mut cursor = node.walk();
            let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
            children.len() == 3
                && matches!(node_text(children[1], source), "==" | "is" | "<=" | ">=")
                && py_same_pure_expr(children[0], children[2], source)
        }
        _ => false,
    }
}

fn is_python_tautology_call(call: Node<'_>, source: &str) -> bool {
    let Some(func) = call.child_by_field_name("function") else {
        return false;
    };
    let name = node_text(func, source);
    let Some(args_node) = call.child_by_field_name("arguments") else {
        return false;
    };
    let mut cursor = args_node.walk();
    let args: Vec<Node<'_>> = args_node
        .named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect();
    match name {
        "self.assertTrue" => args
            .first()
            .is_some_and(|a| is_python_always_truthy(*a, source)),
        "self.assertFalse" => args.first().is_some_and(|a| a.kind() == "false"),
        "self.assertIsNone" => args.first().is_some_and(|a| a.kind() == "none"),
        "self.assertEqual" | "self.assertIs" => {
            args.len() >= 2 && py_same_pure_expr(args[0], args[1], source)
        }
        _ => false,
    }
}

fn py_same_pure_expr(a: Node<'_>, b: Node<'_>, source: &str) -> bool {
    let pure = |n: Node<'_>| {
        matches!(
            n.kind(),
            "true" | "false" | "none" | "integer" | "float" | "string" | "identifier" | "attribute"
        )
    };
    pure(a)
        && pure(b)
        && normalize_literal(node_text(a, source)) == normalize_literal(node_text(b, source))
}

fn is_inside_python_branch_in_test(node: Node<'_>, source: &str) -> bool {
    let mut saw_branch = false;
    let mut cur = node.parent();
    while let Some(current) = cur {
        match current.kind() {
            "if_statement" | "match_statement" | "except_clause" | "conditional_expression" => {
                saw_branch = true;
            }
            "function_definition" if is_python_test_fn(current, source) => {
                return saw_branch;
            }
            _ => {}
        }
        cur = current.parent();
    }
    false
}
