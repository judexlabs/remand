use toml::Value;

use super::ConfigError;

const REMOVED_BUILTINS: &[&str] = &["python", "go"];
const LEGACY_KEYS: &[&str] = &["select", "ignore", "line_length", "allow_go_vet_fallback"];

pub(super) fn reject_legacy_builtin_languages(raw: &str) -> Result<(), ConfigError> {
    let Ok(doc) = toml::from_str::<Value>(raw) else {
        return Ok(());
    };
    let Some(languages) = doc.get("languages").and_then(Value::as_table) else {
        return Ok(());
    };

    for &lang in REMOVED_BUILTINS {
        let Some(table) = languages.get(lang).and_then(Value::as_table) else {
            continue;
        };
        let has_bool_fmt = table.get("fmt").is_some_and(Value::is_bool);
        let has_legacy_key = LEGACY_KEYS.iter().any(|key| table.contains_key(*key));
        let has_custom_lint_table = table.get("lint").is_some_and(Value::is_table);
        let has_custom_fmt_table = table.get("fmt").is_some_and(Value::is_table);

        if has_bool_fmt || has_legacy_key || (!has_custom_lint_table && !has_custom_fmt_table) {
            return Err(ConfigError::Validation {
                message: format!(
                    "built-in `{lang}` support was removed in remand 0.4; delete `[languages.{lang}]` or define a custom language pack with `[languages.{lang}.lint]`"
                ),
            });
        }
    }

    Ok(())
}
