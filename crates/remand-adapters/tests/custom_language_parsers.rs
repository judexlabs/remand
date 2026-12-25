use remand_adapters::custom::{
    CustomDiagDefaults, parse_generic_json_diagnostics, parse_regex_diagnostics,
    parse_sarif_diagnostics,
};

fn assert_guidance(d: &CustomDiagDefaults, why: &str, fix: &str, do_not: &str) {
    assert_eq!(
        (why, fix, do_not),
        (d.why.as_str(), d.fix.as_str(), d.do_not.as_str())
    );
}

#[test]
fn custom_lint_parses_sarif_json_and_regex_formats() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let d = CustomDiagDefaults {
        why: "SQL must remain deterministic.".to_owned(),
        fix: "Fix the reported SQL issue.".to_owned(),
        do_not: "Suppress SQL lint warnings inline.".to_owned(),
    };
    let uri = format!("file://{}/db/schema.sql", root.display());
    let sarif = serde_json::json!({
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": { "name": "sqlfluff" } },
            "results": [{
                "ruleId": "LT01", "level": "error",
                "message": { "text": "Unnecessary trailing whitespace" },
                "locations": [{ "physicalLocation": {
                    "artifactLocation": { "uri": uri },
                    "region": { "startLine": 4, "startColumn": 12, "endLine": 4, "endColumn": 14 }
                }}]
            }]
        }]
    })
    .to_string();
    let s = parse_sarif_diagnostics(&sarif, root, "apps/api", "sql", &d).unwrap_or_default();
    assert_eq!(s.len(), 1);
    assert_eq!(
        (s[0].rule_id.as_str(), s[0].file.as_str()),
        ("LT01", "apps/api/db/schema.sql")
    );
    assert_eq!(
        (s[0].line, s[0].col, s[0].end_line, s[0].end_col),
        (4, 12, Some(4), Some(14))
    );
    assert_guidance(&d, &s[0].why, &s[0].fix, &s[0].do_not);
    assert_eq!(s[0].engine, "sqlfluff");

    let json = serde_json::json!({
        "diagnostics": [{
            "file": "./migrations/001.sql",
            "line": 7,
            "column": 3,
            "rule": "CP01",
            "message": "Uppercase keywords"
        }]
    })
    .to_string();
    let j = parse_generic_json_diagnostics(&json, root, ".", "sql", &d).unwrap_or_default();
    assert_eq!(j.len(), 1);
    assert_eq!(
        (
            j[0].rule_id.as_str(),
            j[0].file.as_str(),
            j[0].line,
            j[0].col
        ),
        ("CP01", "migrations/001.sql", 7, 3)
    );
    assert_guidance(&d, &j[0].why, &j[0].fix, &j[0].do_not);

    let pat =
        r"^(?P<file>[^:]+):(?P<line>\d+):(?P<col>\d+):(?P<rule>[A-Z0-9]+):\s*(?P<message>.+)$";
    let rx_out = "migrations/002.sql:9:2:AL01: Missing alias\nignored summary line\n";
    let r = parse_regex_diagnostics(rx_out, pat, root, "svc", "sql", &d).unwrap_or_default();
    assert_eq!(r.len(), 1);
    assert_eq!(
        (
            r[0].rule_id.as_str(),
            r[0].file.as_str(),
            r[0].line,
            r[0].col
        ),
        ("AL01", "svc/migrations/002.sql", 9, 2)
    );
    assert_eq!(r[0].summary, "Missing alias");
    assert_guidance(&d, &r[0].why, &r[0].fix, &r[0].do_not);
}
