#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    Plain,
    Comment,
    Quoted,
    Number,
    Keyword,
}

impl Tone {
    pub fn color(self) -> Option<[u8; 4]> {
        match self {
            Tone::Plain => None,
            Tone::Comment => Some([236, 238, 244, 110]),
            Tone::Quoted => Some([176, 224, 168, 255]),
            Tone::Number => Some([255, 200, 160, 255]),
            Tone::Keyword => Some([196, 170, 255, 255]),
        }
    }
}

struct Lang {
    line: &'static str,
    block: bool,
    quotes: &'static str,
    keywords: &'static str,
    fold: bool,
}

const RUST: &str = "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while";
const PYTHON: &str =
    "False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return self try while with yield";
const SCRIPT: &str = "as async await break case catch class const continue default delete do else enum export extends false finally for from function if implements import in instanceof interface let new null of private protected public readonly return static super switch this throw true try type typeof undefined var void while yield";
const C_LIKE: &str = "auto bool break case catch char class const continue default defer do double else enum extern false final float for fun func go if import int interface let long namespace new nil null nullptr override package private protected public return short signed sizeof static struct switch template this throw true try typedef union unsigned using val var virtual void volatile when while";
const SHELL: &str = "case do done elif else esac exit export fi for function if in local readonly return set then unset until while";
const DATA: &str = "false null true";
const SQL: &str = "alter and as by create delete distinct drop from group having index inner insert into join key left limit not null on or order outer primary right select set table union update values where";

fn lang(name: &str) -> Option<Lang> {
    let (line, block, quotes, keywords) = match name.to_ascii_lowercase().as_str() {
        "rust" | "rs" => ("//", true, "\"", RUST),
        "python" | "py" => ("#", false, "\"'", PYTHON),
        "javascript" | "js" | "jsx" | "mjs" | "cjs" | "typescript" | "ts" | "tsx" => ("//", true, "\"'`", SCRIPT),
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "c++" | "java" | "cs" | "csharp" | "go" | "kotlin" | "kt" | "swift" | "dart" | "scala" | "glsl" | "wgsl" | "cu" | "cuh" => ("//", true, "\"'", C_LIKE),
        "sh" | "bash" | "zsh" | "shell" | "ps1" | "powershell" => ("#", false, "\"'", SHELL),
        "yaml" | "yml" | "toml" => ("#", false, "\"'", DATA),
        "json" | "jsonc" | "json5" => ("//", true, "\"", DATA),
        "sql" => ("--", true, "'\"", SQL),
        _ => return None,
    };
    Some(Lang { line, block, quotes, keywords, fold: keywords == SQL })
}

fn quoted(rest: &str, quote: char, rust: bool) -> (usize, Tone) {
    let mut chars = rest.char_indices().skip(1);
    if rust && quote == '\'' {
        let close = match chars.next() {
            Some((_, '\\')) => chars.nth(1),
            Some(_) => chars.next(),
            None => None,
        };
        return close.filter(|c| c.1 == '\'').map_or((1, Tone::Plain), |c| (c.0 + 1, Tone::Quoted));
    }
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => _ = chars.next(),
            '\n' if quote != '`' => return (i, Tone::Quoted),
            c if c == quote => return (i + 1, Tone::Quoted),
            _ => {}
        }
    }
    (rest.len(), Tone::Quoted)
}

// shortcut: one pass with no grammar, and a string ends with its line, so a comment or string that spans lines of a diff is coloured on its first line only; add a real highlighter if that reads badly
pub fn spans(text: &str, name: &str) -> Vec<(usize, Tone)> {
    let Some(l) = lang(name) else { return vec![(text.len(), Tone::Plain)] };
    let rust = l.keywords == RUST;
    let mut out: Vec<(usize, Tone)> = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let first = rest.chars().next().unwrap_or(' ');
        let spaced = text[..i].chars().next_back().is_none_or(char::is_whitespace);
        let (len, tone) = if rest.starts_with(l.line) && (spaced || l.line == "//") {
            (rest.find('\n').unwrap_or(rest.len()), Tone::Comment)
        } else if l.block && rest.starts_with("/*") {
            (rest[2..].find("*/").map_or(rest.len(), |n| n + 4), Tone::Comment)
        } else if l.quotes.contains(first) || (rust && first == '\'') {
            quoted(rest, first, rust)
        } else if first.is_ascii_digit() {
            let b = rest.as_bytes();
            let n = (1..b.len()).find(|&n| !(b[n].is_ascii_alphanumeric() || b[n] == b'_' || (b[n] == b'.' && b.get(n + 1).is_some_and(u8::is_ascii_digit))));
            (n.unwrap_or(b.len()), Tone::Number)
        } else if first.is_alphabetic() || first == '_' {
            let n = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
            let word = &rest[..n];
            let known = l.keywords.split(' ').any(|k| if l.fold { k.eq_ignore_ascii_case(word) } else { k == word });
            (n, if known { Tone::Keyword } else { Tone::Plain })
        } else {
            (first.len_utf8(), Tone::Plain)
        };
        i += len;
        match out.last_mut() {
            Some(last) if last.1 == tone => last.0 = i,
            _ => out.push((i, tone)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toned(text: &str, name: &str) -> Vec<(String, Tone)> {
        let mut at = 0;
        let pieces = spans(text, name).into_iter().map(|(end, tone)| (text[std::mem::replace(&mut at, end)..end].to_string(), tone));
        pieces.filter(|p| p.1 != Tone::Plain).collect()
    }

    #[test]
    fn code_is_split_into_keywords_strings_numbers_and_comments() {
        use Tone::*;
        let own = |all: &[(&str, Tone)]| all.iter().map(|(t, tone)| (t.to_string(), *tone)).collect::<Vec<_>>();
        assert_eq!(toned("let x: &'a str = \"a // b\"; // done\nfn f() -> u8 { b'\\n' + 0x1f }", "rust"), own(&[
            ("let", Keyword), ("\"a // b\"", Quoted), ("// done", Comment), ("fn", Keyword), ("'\\n'", Quoted), ("0x1f", Number),
        ]));
        assert_eq!(toned("def f(n):  # twice\n    return n * 2.5 if n else 'x#y'", "py"), own(&[
            ("def", Keyword), ("# twice", Comment), ("return", Keyword), ("2.5", Number), ("if", Keyword), ("else", Keyword), ("'x#y'", Quoted),
        ]));
        assert_eq!(toned("echo $# \"it's\" /* no */ item1", "sh"), own(&[("\"it's\"", Quoted)]));
        assert_eq!(toned("SELECT a FROM t -- all", "sql"), own(&[("SELECT", Keyword), ("FROM", Keyword), ("-- all", Comment)]));
        assert_eq!(toned("const s = `a\nb` /* c\nd */ + 1..2", "ts"), own(&[("const", Keyword), ("`a\nb`", Quoted), ("/* c\nd */", Comment), ("1", Number), ("2", Number)]));
        assert_eq!(spans("let x = \"é", "text"), [(11, Plain)], "an unknown language stays plain");
        assert_eq!(spans("\"é", "rust"), [(3, Quoted)], "an open string ends with the text");
    }
}
