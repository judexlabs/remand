use std::cell::RefCell;

use tree_sitter::{Language, Parser, Tree};

use crate::GuardError;
use crate::language::GuardLang;

#[derive(Default)]
struct ParserPool {
    ts: Option<Parser>,
    tsx: Option<Parser>,
    js: Option<Parser>,
    rust: Option<Parser>,
    python: Option<Parser>,
    go: Option<Parser>,
}

impl ParserPool {
    fn slot_mut(&mut self, lang: GuardLang) -> &mut Option<Parser> {
        match lang {
            GuardLang::TypeScript => &mut self.ts,
            GuardLang::Tsx => &mut self.tsx,
            GuardLang::JavaScript => &mut self.js,
            GuardLang::Rust => &mut self.rust,
            GuardLang::Python => &mut self.python,
            GuardLang::Go => &mut self.go,
        }
    }
}

thread_local! {
    static PARSER_POOL: RefCell<ParserPool> = RefCell::new(ParserPool::default());
}

fn ts_language(lang: GuardLang) -> Language {
    match lang {
        GuardLang::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        GuardLang::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        GuardLang::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
        GuardLang::Rust => tree_sitter_rust::LANGUAGE.into(),
        GuardLang::Python => tree_sitter_python::LANGUAGE.into(),
        GuardLang::Go => tree_sitter_go::LANGUAGE.into(),
    }
}

pub(crate) fn parse_source(lang: GuardLang, source: &str, file: &str) -> Result<Tree, GuardError> {
    PARSER_POOL.with(|pool| {
        let mut pool = pool.borrow_mut();
        let slot = pool.slot_mut(lang);
        let parser = match slot {
            Some(existing) => existing,
            None => {
                let mut created = Parser::new();
                created
                    .set_language(&ts_language(lang))
                    .map_err(|source| GuardError::LanguageInit { lang, source })?;
                slot.insert(created)
            }
        };
        parser
            .parse(source, None)
            .ok_or_else(|| GuardError::ParseFailed {
                file: file.to_owned(),
                lang,
            })
    })
}
