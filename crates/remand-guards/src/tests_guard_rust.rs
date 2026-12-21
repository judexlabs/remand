use std::collections::HashSet;

use remand_core::diagnostic::Diagnostic;
use tree_sitter::Node;

use crate::ast_util::{is_in_rust_cfg_test, node_text, node_touches_added_line, walk_tree};
use crate::tests_guard::{TestCheckContext, TestCounts, normalize_literal, push_diag};
use crate::tests_guard_rust_tokens::{
    is_rust_pure_atom, is_rust_tautology_expr, split_top_level, strip_outer_delims,
    strip_outer_parens,
};

const RUST_ASSERT_MACROS: &[&str] = &[
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "assert_matches",
    "prop_assert",
    "prop_assert_eq",
    "prop_assert_ne",
];

const RUST_SLEEP_PATHS: &[&str] = &[
    "std::thread::sleep",
    "core::thread::sleep",
    "thread::sleep",
    "tokio::time::sleep",
    "tokio::time::sleep_until",
    "async_std::task::sleep",
    "smol::Timer::after",
    "futures_timer::Delay::new",
];

pub(super) fn count_rust_tests(root: Node<'_>, source: &str, is_test_file: bool) -> TestCounts {
    let mut counts = TestCounts::default();
    walk_tree(root, |node| {
        if !is_test_file && !is_in_rust_cfg_test(node, source) {
            return;
        }
        match node.kind() {
            "function_item" if is_rust_test_fn(node, source) => {
                counts.test_blocks += 1;
            }
            "macro_invocation" if is_rust_assert_macro(node, source) => {
                counts.assertions += 1;
            }
            _ => {}
        }
    });
    counts
}

pub(super) fn check_rust_test_file(
    root: Node<'_>,
    ctx: &TestCheckContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let imported_sleeps = collect_imported_rust_sleeps(root, ctx.source);
    walk_tree(root, |node| match node.kind() {
        "attribute_item" | "inner_attribute_item" => {
            if !node_touches_added_line(node, ctx.added_lines)
                || !rust_attr_in_test_context(node, ctx.source, ctx.is_test_file)
            {
                return;
            }
            if let Some(reason) = detect_rust_ignore_attr(node, ctx.source) {
                push_diag(diagnostics, "RMD-TST-001", ctx.file, node, reason);
            } else if let Some(reason) = detect_rust_flake_attr(node, ctx.source) {
                push_diag(diagnostics, "RMD-TST-005", ctx.file, node, reason);
            }
        }
        "function_item" => {
            if (!ctx.is_test_file && !is_in_rust_cfg_test(node, ctx.source))
                || !is_rust_test_fn(node, ctx.source)
            {
                return;
            }
            if node_touches_added_line(node, ctx.added_lines)
                && node
                    .child_by_field_name("body")
                    .is_some_and(is_empty_rust_block)
            {
                push_diag(
                    diagnostics,
                    "RMD-TST-003",
                    ctx.file,
                    node,
                    "empty Rust test body performs no verification".to_owned(),
                );
            }
        }
        "macro_invocation" => {
            if (!ctx.is_test_file && !is_in_rust_cfg_test(node, ctx.source))
                || !is_rust_assert_macro(node, ctx.source)
                || !node_touches_added_line(node, ctx.added_lines)
            {
                return;
            }
            if is_rust_tautology_macro(node, ctx.source) {
                push_diag(
                    diagnostics,
                    "RMD-TST-003",
                    ctx.file,
                    node,
                    "tautological Rust assertion always passes".to_owned(),
                );
            }
            if is_inside_rust_branch_in_test(node, ctx.source) {
                push_diag(
                    diagnostics,
                    "RMD-INT-003",
                    ctx.file,
                    node,
                    "conditional assertion hidden inside `if` or `match` in test body".to_owned(),
                );
            }
        }
        "call_expression" => {
            if !ctx.is_test_file && !is_in_rust_cfg_test(node, ctx.source) {
                return;
            }
            let Some(func) = node.child_by_field_name("function") else {
                return;
            };
            if node_touches_added_line(func, ctx.added_lines)
                && is_rust_sleep_call(func, ctx.source, &imported_sleeps)
            {
                push_diag(
                    diagnostics,
                    "RMD-TST-004",
                    ctx.file,
                    node,
                    "fixed wall-clock sleep inside Rust test code".to_owned(),
                );
            }
        }
        _ => {}
    });
}

fn rust_attr_in_test_context(attr: Node<'_>, source: &str, is_test_file: bool) -> bool {
    if is_test_file || is_in_rust_cfg_test(attr, source) {
        return true;
    }
    let mut next = attr.next_sibling();
    while let Some(sib) = next {
        match sib.kind() {
            "attribute_item" | "line_comment" | "block_comment" => next = sib.next_sibling(),
            "function_item" => return is_in_rust_cfg_test(sib, source),
            _ => return false,
        }
    }
    false
}

fn is_rust_test_fn(func: Node<'_>, source: &str) -> bool {
    let mut prev = func.prev_sibling();
    while let Some(sib) = prev {
        match sib.kind() {
            "attribute_item" => {
                if let Some(head) = rust_attr_head(sib, source)
                    && matches!(last_segment(head), "test" | "rstest" | "bench")
                {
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

fn rust_attr_head<'a>(attr_item: Node<'_>, source: &'a str) -> Option<&'a str> {
    let mut cursor = attr_item.walk();
    let attr = attr_item
        .named_children(&mut cursor)
        .find(|child| child.kind() == "attribute")?;
    let mut attr_cursor = attr.walk();
    let head = attr.named_children(&mut attr_cursor).next()?;
    Some(node_text(head, source))
}

fn detect_rust_ignore_attr(attr_item: Node<'_>, source: &str) -> Option<String> {
    let head = rust_attr_head(attr_item, source)?;
    if last_segment(head) == "ignore" {
        return Some("Rust `#[ignore]` marker skips test execution".to_owned());
    }
    if head == "cfg_attr" {
        let compact: String = node_text(attr_item, source)
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .collect();
        if compact.contains(",ignore]")
            || compact.contains(",ignore=")
            || compact.contains(",ignore,")
            || compact.contains(",ignore)")
        {
            return Some("Rust `#[cfg_attr(..., ignore)]` marker skips test execution".to_owned());
        }
    }
    None
}

fn detect_rust_flake_attr(attr_item: Node<'_>, source: &str) -> Option<String> {
    let head = rust_attr_head(attr_item, source)?;
    let seg = last_segment(head);
    if matches!(seg, "timeout" | "retry" | "flaky") {
        return Some(format!(
            "Rust `#[{head}]` attribute masks flaky or slow tests"
        ));
    }
    if head == "cfg_attr" {
        let compact: String = node_text(attr_item, source)
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .collect();
        if compact.contains(",timeout(")
            || compact.contains(",retry(")
            || compact.contains(",retry]")
            || compact.contains(",flaky(")
            || compact.contains(",flaky]")
        {
            return Some("Rust `#[cfg_attr(...)]` masks flaky or slow tests".to_owned());
        }
    }
    None
}

fn is_rust_assert_macro(node: Node<'_>, source: &str) -> bool {
    let Some(macro_node) = node.child_by_field_name("macro") else {
        return false;
    };
    RUST_ASSERT_MACROS.contains(&last_segment(node_text(macro_node, source)))
}

fn is_empty_rust_block(block: Node<'_>) -> bool {
    let mut cursor = block.walk();
    block
        .named_children(&mut cursor)
        .all(|child| matches!(child.kind(), "line_comment" | "block_comment"))
}

fn is_rust_tautology_macro(node: Node<'_>, source: &str) -> bool {
    let Some(macro_node) = node.child_by_field_name("macro") else {
        return false;
    };
    let name = last_segment(node_text(macro_node, source));
    let mut cursor = node.walk();
    let Some(tt) = node.child_by_field_name("arguments").or_else(|| {
        node.named_children(&mut cursor)
            .find(|child| child.kind() == "token_tree")
    }) else {
        return false;
    };
    let raw = strip_outer_delims(node_text(tt, source));
    let args = split_top_level(raw, ',');
    match name {
        "assert" | "debug_assert" => args
            .first()
            .is_some_and(|expr| is_rust_tautology_expr(expr)),
        "assert_eq" | "debug_assert_eq" if args.len() >= 2 => {
            let lhs = strip_outer_parens(args[0]);
            let rhs = strip_outer_parens(args[1]);
            is_rust_pure_atom(lhs)
                && is_rust_pure_atom(rhs)
                && normalize_literal(lhs) == normalize_literal(rhs)
        }
        _ => false,
    }
}

fn collect_imported_rust_sleeps(root: Node<'_>, source: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    walk_tree(root, |node| {
        if node.kind() != "use_declaration" {
            return;
        }
        let text = node_text(node, source);
        let in_sleep_mod =
            text.contains("thread::") || text.contains("time::") || text.contains("task::");
        if !in_sleep_mod {
            return;
        }
        walk_tree(node, |child| match child.kind() {
            "use_as_clause" => {
                if let (Some(path), Some(alias)) = (
                    child.child_by_field_name("path"),
                    child.child_by_field_name("alias"),
                ) && last_segment(node_text(path, source)) == "sleep"
                {
                    names.insert(node_text(alias, source).to_owned());
                }
            }
            "scoped_identifier" => {
                if child.parent().is_some_and(|p| p.kind() == "use_as_clause") {
                    return;
                }
                if last_segment(node_text(child, source)) == "sleep" {
                    names.insert("sleep".to_owned());
                }
            }
            "identifier"
                if child.parent().is_some_and(|p| p.kind() == "use_list")
                    && node_text(child, source) == "sleep" =>
            {
                names.insert("sleep".to_owned());
            }
            _ => {}
        });
    });
    names
}

fn is_rust_sleep_call(func: Node<'_>, source: &str, imported: &HashSet<String>) -> bool {
    let compact: String = node_text(func, source)
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect();
    RUST_SLEEP_PATHS.contains(&compact.as_str()) || imported.contains(&compact)
}

fn is_inside_rust_branch_in_test(node: Node<'_>, source: &str) -> bool {
    let mut saw_branch = false;
    let mut cur = node.parent();
    while let Some(current) = cur {
        match current.kind() {
            "if_expression" | "match_expression" => saw_branch = true,
            "function_item" if is_rust_test_fn(current, source) => {
                return saw_branch;
            }
            _ => {}
        }
        cur = current.parent();
    }
    false
}

fn last_segment(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path).trim()
}
