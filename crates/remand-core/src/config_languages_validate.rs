use super::{
    BUILTIN_LANGUAGES, ConfigError, CustomFmtConfig, CustomLintConfig, CustomLintFormat,
    CustomToolConfig, CustomToolProvider, LanguagesConfig, Toggle, TsFmtOptions, TsLanguageConfig,
    TsPreset, TsSource, is_exact_semver,
};

pub fn validate_languages_config(languages: &LanguagesConfig) -> Result<(), ConfigError> {
    validate_ts_language(&languages.ts)?;
    for (id, lang) in &languages.custom {
        if id.trim().is_empty() || BUILTIN_LANGUAGES.contains(&id.as_str()) {
            return Err(validation_err(format!(
                "invalid custom language key `{id}`"
            )));
        }
        if lang.extensions.is_empty() && lang.manifests.is_empty() {
            return Err(validation_err(format!(
                "languages.{id} must declare at least one entry in `extensions` or `manifests`"
            )));
        }
        if let Some(tool) = &lang.tool {
            validate_custom_tool(id, tool)?;
        }
        if let Some(lint) = &lang.lint {
            validate_custom_lint(id, lint)?;
        }
        if let Some(fmt) = &lang.fmt {
            validate_custom_fmt(id, fmt)?;
        }
    }
    Ok(())
}

fn validate_ts_language(ts: &TsLanguageConfig) -> Result<(), ConfigError> {
    validate_ts_command("lint_command", ts.lint_command.as_deref())?;
    validate_ts_command("fmt_command", ts.fmt_command.as_deref())?;

    if ts.source == TsSource::Managed && (ts.lint_command.is_some() || ts.fmt_command.is_some()) {
        let field = if ts.lint_command.is_some() {
            "lint_command"
        } else {
            "fmt_command"
        };
        return Err(validation_err(format!(
            "languages.ts.{field} cannot be set when source = \"managed\""
        )));
    }

    if ts.source == TsSource::Native {
        let managed_field = if ts.preset != TsPreset::Strict {
            Some("preset")
        } else if !ts.rules.is_empty() {
            Some("rules")
        } else if !ts.overrides.is_empty() {
            Some("overrides")
        } else if ts.fmt_options != TsFmtOptions::default() {
            Some("fmt_options")
        } else if ts.type_aware != Toggle::Auto {
            Some("type_aware")
        } else if ts.type_check != Toggle::Auto {
            Some("type_check")
        } else {
            None
        };
        if let Some(field) = managed_field {
            return Err(validation_err(format!(
                "languages.ts.{field} is managed-only and cannot be set when source = \"native\""
            )));
        }
    }

    Ok(())
}

fn validate_ts_command(field: &str, command: Option<&[String]>) -> Result<(), ConfigError> {
    let Some(argv) = command else {
        return Ok(());
    };
    if argv.is_empty() || argv[0].trim().is_empty() {
        return Err(validation_err(format!(
            "languages.ts.{field} must be non-empty with a non-empty executable in argv[0]"
        )));
    }
    Ok(())
}

fn validate_custom_tool(id: &str, tool: &CustomToolConfig) -> Result<(), ConfigError> {
    if tool.bin.trim().is_empty() {
        return Err(validation_err(format!(
            "languages.{id}.tool.bin must not be empty"
        )));
    }
    match tool.provider {
        CustomToolProvider::System => Ok(()),
        CustomToolProvider::Binary => {
            if !tool
                .version
                .as_deref()
                .is_some_and(|v| !v.trim().is_empty())
            {
                return Err(validation_err(format!(
                    "languages.{id}.tool.version is required for provider \"binary\""
                )));
            }
            if !tool.url.as_deref().is_some_and(|u| !u.trim().is_empty()) {
                return Err(validation_err(format!(
                    "languages.{id}.tool.url is required for provider \"binary\""
                )));
            }
            let sha_ok = tool
                .sha256
                .as_deref()
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
            if !sha_ok {
                return Err(validation_err(format!(
                    "languages.{id}.tool.sha256 must be a 64-character hex string for provider \"binary\""
                )));
            }
            Ok(())
        }
        CustomToolProvider::Npm => {
            if tool.version.is_none() && tool.packages.is_empty() {
                return Err(validation_err(format!(
                    "languages.{id}.tool must specify `version` or `packages` for provider \"npm\""
                )));
            }
            if let Some(version) = &tool.version
                && !is_exact_semver(version)
            {
                return Err(validation_err(format!(
                    "languages.{id}.tool.version `{version}` must be an exact semver version (no ranges)"
                )));
            }
            for (pkg, version) in &tool.packages {
                if pkg.trim().is_empty() || !is_exact_semver(version) {
                    return Err(validation_err(format!(
                        "languages.{id}.tool.packages[\"{pkg}\"] = `{version}` must use a non-empty name and exact semver version"
                    )));
                }
            }
            Ok(())
        }
    }
}

fn validate_custom_lint(id: &str, lint: &CustomLintConfig) -> Result<(), ConfigError> {
    if lint.command.is_empty() {
        return Err(validation_err(format!(
            "languages.{id}.lint.command must not be empty"
        )));
    }
    if let Some(fix_cmd) = &lint.fix_command
        && fix_cmd.is_empty()
    {
        return Err(validation_err(format!(
            "languages.{id}.lint.fix_command must not be empty"
        )));
    }
    if lint.format == CustomLintFormat::Regex {
        let pattern = lint
            .regex
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                validation_err(format!(
                    "languages.{id}.lint.regex is required when format = \"regex\""
                ))
            })?;
        let compiled = regex::Regex::new(pattern).map_err(|err| {
            validation_err(format!(
                "languages.{id}.lint.regex failed to compile: {err}"
            ))
        })?;
        let has_file = compiled.capture_names().flatten().any(|n| n == "file");
        let has_message = compiled.capture_names().flatten().any(|n| n == "message");
        if !has_file || !has_message {
            return Err(validation_err(format!(
                "languages.{id}.lint.regex must define named capture groups `file` and `message`"
            )));
        }
    }
    Ok(())
}

fn validate_custom_fmt(id: &str, fmt: &CustomFmtConfig) -> Result<(), ConfigError> {
    if fmt.command.is_empty() {
        return Err(validation_err(format!(
            "languages.{id}.fmt.command must not be empty"
        )));
    }
    if let Some(check_cmd) = &fmt.check_command
        && check_cmd.is_empty()
    {
        return Err(validation_err(format!(
            "languages.{id}.fmt.check_command must not be empty"
        )));
    }
    Ok(())
}

fn validation_err(message: String) -> ConfigError {
    ConfigError::Validation { message }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::config::{ConfigError, TsSource, parse_config};

    #[test]
    fn validates_ts_source_and_native_commands() {
        let valid_native = r#"
version = 2

[languages.ts]
source = "native"
lint_command = ["vp", "lint"]
fmt_command = ["vp", "fmt"]
fmt = true
fmt_web_assets = true
"#;
        let parsed = match parse_config(valid_native, Path::new("remand.toml")) {
            Ok(cfg) => cfg,
            Err(err) => panic!("expected valid native ts config: {err}"),
        };
        assert_eq!(parsed.languages.ts.source, TsSource::Native);
        assert_eq!(
            parsed.languages.ts.lint_command,
            Some(vec!["vp".to_owned(), "lint".to_owned()])
        );
        assert_eq!(
            parsed.languages.ts.fmt_command,
            Some(vec!["vp".to_owned(), "fmt".to_owned()])
        );
        let round_trip = match toml::to_string(&parsed) {
            Ok(s) => s,
            Err(err) => panic!("serialize failed: {err}"),
        };
        assert_eq!(
            parse_config(&round_trip, Path::new("remand.toml")).ok(),
            Some(parsed)
        );

        let conflict_cases = [
            (
                "native + preset",
                "version = 2\n[languages.ts]\nsource = \"native\"\npreset = \"all\"\n",
                "preset",
            ),
            (
                "native + rules",
                "version = 2\n[languages.ts]\nsource = \"native\"\n[languages.ts.rules]\nno-console = \"error\"\n",
                "rules",
            ),
            (
                "native + overrides",
                "version = 2\n[languages.ts]\nsource = \"native\"\n[[languages.ts.overrides]]\nfiles = [\"src/*.ts\"]\nrules = { no-console = \"off\" }\n",
                "overrides",
            ),
            (
                "native + fmt_options",
                "version = 2\n[languages.ts]\nsource = \"native\"\n[languages.ts.fmt_options]\nprint_width = 80\n",
                "fmt_options",
            ),
            (
                "native + type_aware",
                "version = 2\n[languages.ts]\nsource = \"native\"\ntype_aware = true\n",
                "type_aware",
            ),
            (
                "native + type_check",
                "version = 2\n[languages.ts]\nsource = \"native\"\ntype_check = false\n",
                "type_check",
            ),
            (
                "managed + lint_command",
                "version = 2\n[languages.ts]\nsource = \"managed\"\nlint_command = [\"vp\", \"lint\"]\n",
                "lint_command",
            ),
            (
                "managed + fmt_command",
                "version = 2\n[languages.ts]\nsource = \"managed\"\nfmt_command = [\"vp\", \"fmt\"]\n",
                "fmt_command",
            ),
            (
                "empty lint_command",
                "version = 2\n[languages.ts]\nlint_command = []\n",
                "lint_command",
            ),
            (
                "blank argv[0] in lint_command",
                "version = 2\n[languages.ts]\nlint_command = [\"   \"]\n",
                "lint_command",
            ),
            (
                "empty fmt_command",
                "version = 2\n[languages.ts]\nfmt_command = []\n",
                "fmt_command",
            ),
        ];

        for (label, raw, expected_field) in conflict_cases {
            let err = parse_config(raw, Path::new("remand.toml"));
            assert!(
                matches!(err, Err(ConfigError::Validation { ref message }) if message.contains(expected_field)),
                "expected Validation error mentioning `{expected_field}` for `{label}`, got: {err:?}"
            );
        }
    }
}
