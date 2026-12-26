//! Code block highlighting: keywords, strings, comments and
//! numbers for the common languages. The web's `lib/highlight.ts`, rule for
//! rule: `design/markdown/highlight.json` holds the cases both must pass
//! (the `shared_cases` test below).

use egui::Color32;

/// What a piece of code is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Keyword,
    String,
    Comment,
    Number,
    Text,
}

impl Kind {
    /// The colour (web `index.css` `.hl-*`): One Dark, or One Light on the
    /// light theme. `None` keeps the code's own colour.
    pub fn color(self, light: bool) -> Option<Color32> {
        let hex = match (self, light) {
            (Kind::Keyword, false) => 0xC678DD,
            (Kind::String, false) => 0x98C379,
            (Kind::Comment, false) => 0x7F848E,
            (Kind::Number, false) => 0xD19A66,
            (Kind::Keyword, true) => 0xA626A4,
            (Kind::String, true) => 0x50A14F,
            (Kind::Comment, true) => 0xA0A1A7,
            (Kind::Number, true) => 0x986801,
            (Kind::Text, _) => return None,
        };
        Some(Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8))
    }
}

struct Lang {
    keywords: &'static [&'static str],
    any_case: bool,
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    /// Quote characters; a backtick string may span lines.
    quotes: &'static [char],
    /// Python's """ and ''' strings.
    triple: bool,
}

const C_LIKE: &[&str] = &[
    "auto", "break", "case", "catch", "char", "class", "const", "continue", "default", "do", "double", "else", "enum", "extern", "false",
    "float", "for", "goto", "if", "int", "long", "namespace", "new", "null", "nullptr", "private", "protected", "public", "return", "short",
    "signed", "sizeof", "static", "struct", "switch", "template", "this", "throw", "true", "try", "typedef", "union", "unsigned", "using",
    "virtual", "void", "volatile", "while", "bool", "string", "var", "final", "abstract", "boolean", "extends", "implements", "import",
    "package", "interface", "super", "instanceof",
];

fn lang_of(name: &str) -> Option<Lang> {
    let name = name.to_lowercase();
    let key = match name.as_str() {
        "rs" => "rust",
        "js" | "jsx" | "ts" | "tsx" | "typescript" => "javascript",
        "py" => "python",
        "ex" | "exs" => "elixir",
        "golang" => "go",
        "cpp" | "cc" | "h" | "hpp" | "cs" | "csharp" | "java" | "kotlin" | "kt" => "c",
        "sh" | "shell" | "zsh" => "bash",
        "scss" => "css",
        other => other,
    };
    let slashes: &'static [&'static str] = &["//"];
    let hash: &'static [&'static str] = &["#"];
    let dashes: &'static [&'static str] = &["--"];
    let c_block = Some(("/*", "*/"));
    let lang = match key {
        "rust" => Lang {
            keywords: &[
                "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl",
                "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
                "true", "type", "unsafe", "use", "where", "while",
            ],
            any_case: false,
            line: slashes,
            block: c_block,
            quotes: &['"'],
            triple: false,
        },
        "javascript" => Lang {
            keywords: &[
                "async", "await", "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do", "else", "export",
                "extends", "false", "finally", "for", "from", "function", "if", "import", "in", "instanceof", "let", "new", "null", "of", "return",
                "static", "super", "switch", "this", "throw", "true", "try", "typeof", "undefined", "var", "void", "while", "yield", "interface",
                "type", "enum", "implements", "private", "public", "protected", "readonly", "as", "keyof",
            ],
            any_case: false,
            line: slashes,
            block: c_block,
            quotes: &['"', '\'', '`'],
            triple: false,
        },
        "python" => Lang {
            keywords: &[
                "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "False", "finally",
                "for", "from", "global", "if", "import", "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True",
                "try", "while", "with", "yield",
            ],
            any_case: false,
            line: hash,
            block: None,
            quotes: &['"', '\''],
            triple: true,
        },
        "elixir" => Lang {
            keywords: &[
                "def", "defp", "defmodule", "defstruct", "defimpl", "defprotocol", "defmacro", "do", "end", "fn", "case", "cond", "with", "if",
                "else", "unless", "when", "and", "or", "not", "in", "true", "false", "nil", "alias", "import", "require", "use", "quote", "unquote",
                "receive", "after", "rescue", "catch", "raise",
            ],
            any_case: false,
            line: hash,
            block: None,
            quotes: &['"', '\''],
            triple: false,
        },
        "go" => Lang {
            keywords: &[
                "break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough", "for", "func", "go", "goto", "if", "import",
                "interface", "map", "package", "range", "return", "select", "struct", "switch", "type", "var", "true", "false", "nil",
            ],
            any_case: false,
            line: slashes,
            block: c_block,
            quotes: &['"', '\'', '`'],
            triple: false,
        },
        "c" => Lang { keywords: C_LIKE, any_case: false, line: slashes, block: c_block, quotes: &['"', '\''], triple: false },
        "json" => Lang { keywords: &["true", "false", "null"], any_case: false, line: &[], block: None, quotes: &['"'], triple: false },
        "bash" => Lang {
            keywords: &["if", "then", "else", "elif", "fi", "for", "while", "do", "done", "case", "esac", "function", "in", "return", "local", "export", "echo"],
            any_case: false,
            line: hash,
            block: None,
            quotes: &['"', '\''],
            triple: false,
        },
        "sql" => Lang {
            keywords: &[
                "select", "from", "where", "insert", "into", "update", "delete", "set", "values", "create", "table", "alter", "drop", "join", "left",
                "right", "inner", "outer", "on", "and", "or", "not", "null", "as", "order", "by", "group", "having", "limit", "distinct", "primary",
                "key", "references", "index",
            ],
            any_case: true,
            line: dashes,
            block: c_block,
            quotes: &['"', '\''],
            triple: false,
        },
        "lua" => Lang {
            keywords: &[
                "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local", "nil", "not", "or", "repeat", "return",
                "then", "true", "until", "while",
            ],
            any_case: false,
            line: dashes,
            block: None,
            quotes: &['"', '\''],
            triple: false,
        },
        "css" => Lang { keywords: &[], any_case: false, line: &[], block: c_block, quotes: &['"', '\''], triple: false },
        _ => return None,
    };
    Some(lang)
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The code split into coloured pieces; an unknown language is one piece.
pub fn highlight(code: &str, language: &str) -> Vec<(Kind, String)> {
    let mut out: Vec<(Kind, String)> = Vec::new();
    let mut emit = |kind: Kind, text: &str| {
        if text.is_empty() {
            return;
        }
        match out.last_mut() {
            Some((k, t)) if *k == kind => t.push_str(text),
            _ => out.push((kind, text.to_string())),
        }
    };
    let Some(lang) = lang_of(language) else {
        emit(Kind::Text, code);
        return out;
    };

    let mut i = 0;
    while i < code.len() {
        let rest = &code[i..];
        if let Some((open, close)) = lang.block.filter(|(open, _)| rest.starts_with(open)) {
            let stop = rest[open.len()..].find(close).map_or(code.len(), |e| i + open.len() + e + close.len());
            emit(Kind::Comment, &code[i..stop]);
            i = stop;
            continue;
        }
        if lang.line.iter().any(|m| rest.starts_with(m)) {
            let stop = rest.find('\n').map_or(code.len(), |e| i + e);
            emit(Kind::Comment, &code[i..stop]);
            i = stop;
            continue;
        }
        if lang.triple && (rest.starts_with("\"\"\"") || rest.starts_with("'''")) {
            let q = &rest[..3];
            let stop = rest[3..].find(q).map_or(code.len(), |e| i + 3 + e + 3);
            emit(Kind::String, &code[i..stop]);
            i = stop;
            continue;
        }
        let c = rest.chars().next().expect("non-empty");
        if lang.quotes.contains(&c) {
            // To the closing quote (escapes skipped); a normal quote stops at the line's end.
            let mut j = i + 1;
            while j < code.len() {
                let d = code[j..].chars().next().expect("in bounds");
                if d == c || (c != '`' && d == '\n') {
                    break;
                }
                j += if d == '\\' { 1 + code[j + 1..].chars().next().map_or(0, char::len_utf8) } else { d.len_utf8() };
            }
            let j = j.min(code.len());
            let stop = if code[j..].starts_with(c) { j + 1 } else { j };
            emit(Kind::String, &code[i..stop]);
            i = stop;
            continue;
        }
        let prev = code[..i].chars().next_back();
        if c.is_ascii_digit() && !prev.is_some_and(is_ident) {
            let len = rest.find(|d: char| !(d.is_ascii_alphanumeric() || d == '_' || d == '.')).unwrap_or(rest.len());
            emit(Kind::Number, &rest[..len]);
            i += len;
            continue;
        }
        if is_ident_start(c) && !prev.is_some_and(is_ident) {
            let len = rest.find(|d: char| !is_ident(d)).unwrap_or(rest.len());
            let word = &rest[..len];
            let known = lang.keywords.contains(&word) || (lang.any_case && lang.keywords.contains(&word.to_lowercase().as_str()));
            emit(if known { Kind::Keyword } else { Kind::Text }, word);
            i += len;
            continue;
        }
        emit(Kind::Text, &rest[..c.len_utf8()]);
        i += c.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cases the web runs too (design/markdown/highlight.json).
    #[test]
    fn shared_cases() {
        let file: serde_json::Value = serde_json::from_str(include_str!("../../../../../design/markdown/highlight.json")).expect("highlight.json");
        let code = |k: Kind| match k {
            Kind::Keyword => "k",
            Kind::String => "s",
            Kind::Comment => "c",
            Kind::Number => "n",
            Kind::Text => "t",
        };
        for c in file["cases"].as_array().expect("cases") {
            let got: Vec<_> = highlight(c["input"].as_str().unwrap(), c["lang"].as_str().unwrap())
                .into_iter()
                .map(|(k, t)| serde_json::json!([code(k), t]))
                .collect();
            assert_eq!(serde_json::Value::Array(got), c["tokens"], "{}", c["name"]);
        }
    }
}
