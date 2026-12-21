use std::collections::HashSet;
use std::path::Path;

const JS_CONFIG_PREFIXES: &[&str] = &["vite.config.", "eslint.config.", ".oxlintrc"];

const RECOMMENDED_SUPERSEDED: &[&str] =
    &["RMD-TST-004", "RMD-TST-005", "RMD-INT-001", "RMD-INT-003"];

const STRICT_ONLY_SUPERSEDED: &[&str] = &["RMD-INT-002", "RMD-CMT-001"];

pub fn detect_remand_lint_suppressed_rules(root: &Path) -> HashSet<String> {
    let mut rules = HashSet::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return rules;
    };

    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !JS_CONFIG_PREFIXES
            .iter()
            .any(|prefix| name_str.starts_with(prefix))
        {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let is_yaml = name_str.ends_with(".yml") || name_str.ends_with(".yaml");
        collect_suppressed_rules_from_config(&content, is_yaml, &mut rules);
    }

    rules
}

fn collect_suppressed_rules_from_config(content: &str, is_yaml: bool, out: &mut HashSet<String>) {
    let (stripped, literals) = if is_yaml {
        strip_yaml_comments(content)
    } else {
        strip_js_comments_and_collect_literals(content)
    };

    let has_remand_ref = literals.iter().any(|lit| lit.contains("remand-lint"))
        || (is_yaml && stripped.contains("remand-lint"));
    if !has_remand_ref {
        return;
    }

    for lit in &literals {
        if lit.contains("remand-lint/oxlint/all")
            || lit.contains("remand-lint/configs/all.json")
            || lit.contains("remand-lint/oxlint/strict")
            || lit.contains("remand-lint/configs/strict.json")
        {
            add_all_superseded(out);
        } else if lit.contains("remand-lint/oxlint/recommended")
            || lit.contains("remand-lint/configs/recommended.json")
        {
            add_recommended_superseded(out);
        }
    }

    if is_yaml {
        if stripped.contains("remand-lint/oxlint/all")
            || stripped.contains("remand-lint/configs/all.json")
            || stripped.contains("remand-lint/oxlint/strict")
            || stripped.contains("remand-lint/configs/strict.json")
        {
            add_all_superseded(out);
        } else if stripped.contains("remand-lint/oxlint/recommended")
            || stripped.contains("remand-lint/configs/recommended.json")
        {
            add_recommended_superseded(out);
        }
    }

    collect_eslint_preset_refs(&stripped, out);
    collect_explicit_error_rules(&stripped, out);
}

fn add_recommended_superseded(out: &mut HashSet<String>) {
    for rule in RECOMMENDED_SUPERSEDED {
        out.insert((*rule).to_owned());
    }
}

fn add_all_superseded(out: &mut HashSet<String>) {
    add_recommended_superseded(out);
    for rule in STRICT_ONLY_SUPERSEDED {
        out.insert((*rule).to_owned());
    }
}

fn collect_eslint_preset_refs(stripped: &str, out: &mut HashSet<String>) {
    let mut config_holders: Vec<String> = Vec::new();
    let mut namespace_holders: Vec<String> = Vec::new();

    for clause in extract_remand_import_clauses(stripped) {
        let trimmed = clause.trim();
        if let Some(open) = trimmed.find('{')
            && let Some(close_rel) = trimmed[open + 1..].find('}')
        {
            let before = trimmed[..open].trim().trim_end_matches(',').trim();
            if is_identifier(before) {
                namespace_holders.push(before.to_owned());
            }
            for part in trimmed[open + 1..open + 1 + close_rel].split(',') {
                let item = part.trim();
                if item.is_empty() {
                    continue;
                }
                let (orig, alias) = match item.split_once(" as ") {
                    Some((o, a)) => (o.trim(), a.trim()),
                    None => (item, item),
                };
                match orig {
                    "all" | "strict" => add_all_superseded(out),
                    "recommended" => add_recommended_superseded(out),
                    "configs" if is_identifier(alias) => config_holders.push(alias.to_owned()),
                    _ => {}
                }
            }
        } else if let Some(rest) = trimmed.strip_prefix('*') {
            if let Some(alias) = rest.trim().strip_prefix("as ") {
                let name = alias.trim();
                if is_identifier(name) {
                    namespace_holders.push(name.to_owned());
                }
            }
        } else if is_identifier(trimmed) {
            namespace_holders.push(trimmed.to_owned());
        }
    }

    for holder in config_holders {
        check_preset_members(stripped, &holder, out);
    }
    for ns in namespace_holders {
        check_preset_members(stripped, &ns, out);
        check_preset_members(stripped, &format!("{ns}.configs"), out);
    }
}

fn check_preset_members(code: &str, prefix: &str, out: &mut HashSet<String>) {
    if contains_member_access(code, prefix, "all") || contains_member_access(code, prefix, "strict")
    {
        add_all_superseded(out);
    }
    if contains_member_access(code, prefix, "recommended") {
        add_recommended_superseded(out);
    }
}

fn extract_remand_import_clauses(code: &str) -> Vec<&str> {
    let mut clauses = Vec::new();
    let mut offset = 0usize;
    while let Some(rel) = code.get(offset..).and_then(|s| s.find("import")) {
        let start = offset + rel;
        let before_ok = start == 0
            || code[..start]
                .chars()
                .next_back()
                .is_some_and(|ch| !is_ident_char(ch));
        let after_kw = start + "import".len();
        let after_ok = code[after_kw..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_whitespace() || ch == '{' || ch == '*');
        offset = after_kw;
        if !before_ok || !after_ok {
            continue;
        }

        let Some(stmt_end) = code[after_kw..]
            .find(';')
            .or_else(|| code[after_kw..].find('\n'))
        else {
            break;
        };
        let stmt = &code[after_kw..after_kw + stmt_end];
        if let Some(from_idx) = find_keyword_from(stmt) {
            let spec = stmt[from_idx + 4..].trim();
            if let Some(spec_lit) = extract_leading_quoted(spec)
                && (spec_lit == "@judexlabs/remand-lint"
                    || spec_lit == "remand-lint"
                    || spec_lit.contains("remand-lint/eslint"))
            {
                clauses.push(stmt[..from_idx].trim());
            }
        }
    }
    clauses
}

fn find_keyword_from(stmt: &str) -> Option<usize> {
    let mut offset = 0usize;
    while let Some(rel) = stmt.get(offset..).and_then(|s| s.find("from")) {
        let idx = offset + rel;
        let before_ok = idx == 0
            || stmt[..idx]
                .chars()
                .next_back()
                .is_some_and(|ch| ch.is_whitespace() || ch == '}' || ch == '\'' || ch == '"');
        let after = idx + 4;
        let after_ok = stmt[after..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_whitespace() || ch == '\'' || ch == '"');
        if before_ok && after_ok {
            return Some(idx);
        }
        offset = after;
    }
    None
}

fn extract_leading_quoted(text: &str) -> Option<&str> {
    let mut chars = text.chars();
    let quote = chars.next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let rest = &text[quote.len_utf8()..];
    let end = rest.find(quote)?;
    Some(&rest[..end])
}

fn collect_explicit_error_rules(code: &str, out: &mut HashSet<String>) {
    let simple = [
        ("remand-lint/no-fixed-sleep", "RMD-TST-004"),
        ("remand-lint/no-flake-masking", "RMD-TST-005"),
        ("remand-lint/no-silent-catch", "RMD-INT-001"),
        ("remand-lint/no-conditional-expect", "RMD-INT-003"),
        ("remand-lint/contract-comments", "RMD-CMT-001"),
    ];
    for (rule_name, rule_id) in simple {
        if has_rule_enabled_error(code, rule_name) {
            out.insert(rule_id.to_owned());
        }
    }
    if has_rule_enabled_error(code, "remand-lint/no-double-type-assertion")
        && has_rule_enabled_error(code, "remand-lint/no-unsafe-type-escape")
    {
        out.insert("RMD-INT-002".to_owned());
    }
}

fn has_rule_enabled_error(code: &str, rule_name: &str) -> bool {
    for quote in ['"', '\''] {
        let needle = format!("{quote}{rule_name}{quote}");
        let mut offset = 0usize;
        while let Some(rel) = code.get(offset..).and_then(|s| s.find(&needle)) {
            let after_key = offset + rel + needle.len();
            offset = after_key;
            let rest = code[after_key..].trim_start();
            let Some(after_colon) = rest.strip_prefix(':') else {
                continue;
            };
            let val = after_colon.trim_start();
            let severity = val.strip_prefix('[').map_or(val, str::trim_start);
            if severity.starts_with("\"error\"")
                || severity.starts_with("'error'")
                || (severity.starts_with('2')
                    && severity
                        .as_bytes()
                        .get(1)
                        .is_none_or(|b| !b.is_ascii_digit()))
            {
                return true;
            }
        }
    }
    false
}

fn contains_member_access(code: &str, prefix: &str, member: &str) -> bool {
    let needle = format!("{prefix}.{member}");
    let mut offset = 0usize;
    while let Some(rel) = code.get(offset..).and_then(|s| s.find(&needle)) {
        let start = offset + rel;
        let end = start + needle.len();
        let before_ok = start == 0
            || code[..start]
                .chars()
                .next_back()
                .is_some_and(|ch| !is_ident_char(ch) && ch != '.');
        let after_ok = code[end..]
            .chars()
            .next()
            .is_none_or(|ch| !is_ident_char(ch));
        if before_ok && after_ok {
            return true;
        }
        offset = end;
    }
    false
}

fn is_identifier(raw: &str) -> bool {
    let mut chars = raw.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_' || first == '$') && chars.all(is_ident_char)
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '$'
}

fn strip_js_comments_and_collect_literals(source: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(source.len());
    let mut literals = Vec::new();
    let bytes = source.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push(' ');
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            let quote = b;
            let start = i;
            i += 1;
            let mut lit = String::new();
            while i < bytes.len() {
                let cur = bytes[i];
                if cur == b'\\' && i + 1 < bytes.len() {
                    if let Some(ch) = source[i + 1..].chars().next() {
                        lit.push(ch);
                        i += 1 + ch.len_utf8();
                    } else {
                        i += 1;
                    }
                    continue;
                }
                if cur == quote {
                    i += 1;
                    break;
                }
                if let Some(ch) = source[i..].chars().next() {
                    lit.push(ch);
                    i += ch.len_utf8();
                } else {
                    break;
                }
            }
            out.push_str(&source[start..i]);
            literals.push(lit);
            continue;
        }
        if let Some(ch) = source[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    (out, literals)
}

fn strip_yaml_comments(source: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        let mut quote: Option<char> = None;
        let mut escaped = false;
        for ch in line.chars() {
            if let Some(q) = quote {
                out.push(ch);
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == q {
                    quote = None;
                }
                continue;
            }
            if ch == '#' {
                break;
            }
            if ch == '"' || ch == '\'' {
                quote = Some(ch);
            }
            out.push(ch);
        }
        out.push('\n');
    }
    (out, Vec::new())
}
