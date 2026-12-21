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
    let mut start = 0usize;
    let mut i = 0usize;
    while i < input.len() {
        if let Some(next) = advance_literal(input, i) {
            i = next;
            continue;
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            c if c == delim && depth == 0 => {
                parts.push(input[start..i].trim());
                start = i + c.len_utf8();
            }
            _ => {}
        }
        i += ch.len_utf8();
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
    let mut start = 0usize;
    let mut i = 0usize;
    while i < input.len() {
        if let Some(next) = advance_literal(input, i) {
            i = next;
            continue;
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        match ch {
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
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < input.len() {
        if let Some(next) = advance_literal(input, i) {
            i = next;
            continue;
        }
        let ch = input[i..].chars().next()?;
        match ch {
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

fn advance_literal(input: &str, start: usize) -> Option<usize> {
    let rest = input.get(start..)?;
    if let Some(after_quote) = rest.strip_prefix('"') {
        let mut escape = false;
        for (rel, ch) in after_quote.char_indices() {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                return Some(start + 1 + rel + 1);
            }
        }
        return Some(input.len());
    }
    if rest.starts_with('\'') {
        return rust_char_literal_end(input, start);
    }
    None
}

fn rust_char_literal_end(input: &str, start: usize) -> Option<usize> {
    let rest = input.get(start + 1..)?;
    let mut offset = start + 1;
    if let Some(after_slash) = rest.strip_prefix('\\') {
        offset += 1;
        let mut chars = after_slash.chars();
        let esc = chars.next()?;
        offset += esc.len_utf8();
        match esc {
            'n' | 'r' | 't' | '\\' | '\'' | '"' | '0' => {}
            'x' => {
                for _ in 0..2 {
                    let h = chars.next()?;
                    if !h.is_ascii_hexdigit() {
                        return None;
                    }
                    offset += h.len_utf8();
                }
            }
            'u' => {
                if chars.next()? != '{' {
                    return None;
                }
                offset += 1;
                let mut digits = 0usize;
                loop {
                    let c = chars.next()?;
                    offset += c.len_utf8();
                    if c == '}' {
                        break;
                    }
                    if c == '_' {
                        continue;
                    }
                    if !c.is_ascii_hexdigit() {
                        return None;
                    }
                    digits += 1;
                    if digits > 6 {
                        return None;
                    }
                }
                if digits == 0 {
                    return None;
                }
            }
            _ => return None,
        }
        return (chars.next() == Some('\'')).then_some(offset + 1);
    }
    let mut chars = rest.chars();
    let ch = chars.next()?;
    if ch == '\'' {
        return None;
    }
    offset += ch.len_utf8();
    (chars.next() == Some('\'')).then_some(offset + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifetimes_do_not_corrupt_macro_splitting_or_tautology_detection() {
        assert_eq!(
            split_top_level("parse::<T<'a>>(x), parse::<T<'a>>(x)", ','),
            vec!["parse::<T<'a>>(x)", "parse::<T<'a>>(x)"]
        );
        assert_eq!(
            split_top_level("',', '\\'', \"a,b\", '\\u{0041}'", ','),
            vec!["','", "'\\''", "\"a,b\"", "'\\u{0041}'"]
        );
        assert!(is_rust_tautology_expr("is_valid::<Foo<'a>>(x) || true"));
        assert!(is_rust_tautology_expr(
            "is_valid::<Foo<'static>>(x) || true"
        ));
    }
}
