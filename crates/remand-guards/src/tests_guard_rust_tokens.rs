use crate::tests_guard::normalize_literal;

pub(super) fn is_rust_tautology_expr(expr: &str) -> bool {
    let trimmed = strip_outer_parens(expr);
    if trimmed == "true" {
        return true;
    }
    let or_parts = split_top_level_str(trimmed, "||");
    if or_parts.len() > 1 && or_parts.iter().any(|part| is_rust_tautology_expr(part)) {
        return true;
    }
    if let Some((lhs, rhs)) = split_single_eq(trimmed) {
        let lhs = strip_outer_parens(lhs);
        let rhs = strip_outer_parens(rhs);
        return is_rust_pure_atom(lhs)
            && is_rust_pure_atom(rhs)
            && normalize_literal(lhs) == normalize_literal(rhs);
    }
    false
}

pub(super) fn is_rust_pure_atom(raw: &str) -> bool {
    let s = raw.trim();
    if s.is_empty() {
        return false;
    }
    if (s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')) {
        return true;
    }
    !s.chars().any(|ch| {
        matches!(
            ch,
            '(' | ')' | '[' | ']' | '{' | '}' | '!' | ';' | ',' | ' '
        )
    })
}

pub(super) fn strip_outer_delims(raw: &str) -> &str {
    let s = raw.trim();
    for (open, close) in [('(', ')'), ('[', ']'), ('{', '}')] {
        if let Some(inner) = s
            .strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(close))
        {
            return inner;
        }
    }
    s
}

pub(super) fn strip_outer_parens(raw: &str) -> &str {
    let mut s = raw.trim();
    while s.starts_with('(') && s.ends_with(')') {
        let mut depth = 0usize;
        let mut wraps_all = true;
        for (idx, ch) in s.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && idx + ch.len_utf8() < s.len() {
                        wraps_all = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if wraps_all {
            s = s[1..s.len() - 1].trim();
        } else {
            break;
        }
    }
    s
}

pub(super) fn split_top_level(input: &str, delim: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut in_str: Option<char> = None;
    let mut escape = false;
    let mut start = 0usize;
    for (idx, ch) in input.char_indices() {
        if let Some(quote) = in_str {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == quote {
                in_str = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => in_str = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            c if c == delim && depth == 0 => {
                parts.push(input[start..idx].trim());
                start = idx + c.len_utf8();
            }
            _ => {}
        }
    }
    let tail = input[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn split_top_level_str<'a>(input: &'a str, delim: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut in_str: Option<char> = None;
    let mut escape = false;
    let mut start = 0usize;
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = input[i..].chars().next().unwrap_or('\0');
        if let Some(quote) = in_str {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == quote {
                in_str = None;
            }
            i += ch.len_utf8();
            continue;
        }
        match ch {
            '"' | '\'' => in_str = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 && input[i..].starts_with(delim) => {
                parts.push(input[start..i].trim());
                i += delim.len();
                start = i;
                continue;
            }
            _ => {}
        }
        i += ch.len_utf8();
    }
    parts.push(input[start..].trim());
    parts
}

fn split_single_eq(input: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    let mut in_str: Option<char> = None;
    let mut escape = false;
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = input[i..].chars().next()?;
        if let Some(quote) = in_str {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == quote {
                in_str = None;
            }
            i += ch.len_utf8();
            continue;
        }
        match ch {
            '"' | '\'' => in_str = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            '=' if depth == 0 && input[i..].starts_with("==") => {
                let prev = i.checked_sub(1).and_then(|p| bytes.get(p).copied());
                let next = bytes.get(i + 2).copied();
                if !matches!(prev, Some(b'!' | b'<' | b'>' | b'=')) && next != Some(b'=') {
                    return Some((input[..i].trim(), input[i + 2..].trim()));
                }
            }
            _ => {}
        }
        i += ch.len_utf8();
    }
    None
}
