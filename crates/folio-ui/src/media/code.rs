//! Highlighted code (SPEC §7): lexers in this program for a few languages; code in any other
//! language, or in none, is plain. What is found are kinds of words, not colours: the page gives
//! the colours of its theme when it draws, so a new theme needs no new reading.

use rune_highlights::{Highlighter, Lang};
use rune_kit::syntax::{Highlight, Paint, Syntax};

/// The languages that are highlighted, by the lexer's name, and how a fence may name them.
const LANGUAGES: [(&str, &[&str]); 10] = [
    ("rust", &["rust", "rs"]),
    ("python", &["python", "py", "python3"]),
    ("javascript", &["javascript", "js", "jsx", "mjs", "cjs"]),
    ("typescript", &["typescript", "ts", "tsx"]),
    ("go", &["go", "golang"]),
    ("json", &["json", "jsonc"]),
    ("yaml", &["yaml", "yml"]),
    ("toml", &["toml"]),
    ("sql", &["sql"]),
    ("bash", &["sh", "bash", "zsh", "shell"]),
];

/// The most code that is highlighted, in bytes; more of it is plain.
pub const MAX_BYTES: usize = 128 * 1024;

/// The lexer of a fence's language, in any case. `None`: the code is plain.
pub fn language(tag: &str) -> Option<&'static str> {
    let named = |names: &&[&str]| names.iter().any(|n| n.eq_ignore_ascii_case(tag));
    LANGUAGES
        .iter()
        .find(|(_, names)| named(names))
        .map(|(lexer, _)| *lexer)
}

/// The kinds of words of `code`. It takes long for much code: not for the window's thread.
pub fn read(lexer: &str, code: &str) -> Vec<Highlight> {
    let Some(lexer) = Lang::from_name(lexer).filter(|_| code.len() <= MAX_BYTES) else {
        return Vec::new();
    };
    let found = Highlighter::new().highlight(lexer, code).into_iter();
    found
        .filter_map(|(range, token)| Some((range, Paint::Kind(kind(token.name())?))))
        .collect()
}

/// The kind of a lexer's word by its name, as `keyword.control`; `None`: the colour of the code.
fn kind(name: &str) -> Option<Syntax> {
    Some(match name {
        "keyword.operator" => Syntax::Operator,
        "string.escape" | "string.special" | "variable.special" => Syntax::Number,
        "string.regex" => Syntax::Regex,
        "punctuation.special" => Syntax::Keyword,
        "variable.parameter" => Syntax::Parameter,
        _ => match name.split('.').next()? {
            "keyword" | "preproc" | "tag" => Syntax::Keyword,
            "string" => Syntax::String,
            "number" | "boolean" | "constant" | "label" | "namespace" | "variant" => Syntax::Number,
            "comment" => Syntax::Comment,
            "type" | "constructor" | "enum" => Syntax::Type,
            "function" => Syntax::Function,
            "property" => Syntax::Property,
            "punctuation" => Syntax::Punctuation,
            "operator" => Syntax::Operator,
            "attribute" => Syntax::Attribute,
            "variable" => Syntax::Variable,
            _ => return None,
        },
    })
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn kind_of(lang: &str, code: &str, word: &str) -> Option<Syntax> {
        let at = code.find(word).unwrap();
        let found = read(language(lang).unwrap(), code);
        let covers = found.iter().find(|(r, _)| r.start <= at && at + word.len() <= r.end);
        covers.map(|(_, p)| match p {
            Paint::Kind(k) => *k,
            Paint::Color(_) => panic!("a colour of its own"),
        })
    }

    #[rstest]
    #[case("rust", "pub fn a() { let s = \"x\"; } // note", "fn", "\"x\"", Some("// note"))]
    #[case("python", "def a():\n    return 'x'  # note", "return", "'x'", Some("# note"))]
    #[case("JS", "const a = 'x'; // note", "const", "'x'", Some("// note"))]
    #[case("ts", "export const a: string = 'x'; // note", "export", "'x'", Some("// note"))]
    #[case("go", "func a() string { return \"x\" } // note", "func", "\"x\"", Some("// note"))]
    #[case("sql", "SELECT a FROM b WHERE c = 'x' -- note", "SELECT", "'x'", Some("-- note"))]
    #[case("sh", "if true; then echo \"x\"; fi # note", "if", "\"x\"", Some("# note"))]
    fn words_have_their_kinds(
        #[case] lang: &str,
        #[case] code: &str,
        #[case] keyword: &str,
        #[case] string: &str,
        #[case] comment: Option<&str>,
    ) {
        assert_eq!(kind_of(lang, code, keyword), Some(Syntax::Keyword));
        assert_eq!(kind_of(lang, code, string), Some(Syntax::String));
        if let Some(c) = comment {
            assert_eq!(kind_of(lang, code, c), Some(Syntax::Comment));
        }
    }

    #[rstest]
    #[case("json", "{\"a\": 12}", "12")]
    #[case("yaml", "a: 12", "12")]
    #[case("toml", "a = 12", "12")]
    fn numbers_of_data_have_their_kind(#[case] lang: &str, #[case] code: &str, #[case] number: &str) {
        assert_eq!(kind_of(lang, code, number), Some(Syntax::Number));
    }

    #[test]
    fn an_unknown_language_and_none_are_plain() {
        for tag in ["", "text", "brainfuck", "rust2", "c++"] {
            assert_eq!(language(tag), None, "{tag}");
        }
    }

    #[test]
    fn code_over_the_limit_is_plain() {
        let long = "let a = 1;\n".repeat(MAX_BYTES / 11 + 1);
        assert!(read("rust", &long).is_empty());
        assert!(!read("rust", &long[..MAX_BYTES - 5]).is_empty());
    }
}
