use serde_json::{Value, json};
use std::path::{Component, Path, PathBuf, Prefix};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Deny,
    Ask,
    Allow,
}

impl Verdict {
    pub const ALL: [Verdict; 3] = [Verdict::Deny, Verdict::Ask, Verdict::Allow];

    pub fn word(self) -> &'static str {
        match self {
            Verdict::Deny => "deny",
            Verdict::Ask => "ask",
            Verdict::Allow => "allow",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub verdict: Verdict,
    pub pattern: String,
    pub folder: Option<PathBuf>,
}

pub fn load() -> Vec<Rule> {
    if cfg!(test) {
        return Vec::new();
    }
    let whole = |t: &str| t.parse::<toml::Table>().is_ok_and(|v| v.get("rule").and_then(toml::Value::as_array).map_or(0, Vec::len) == parse(t).len());
    rules_file().and_then(|p| crate::config::read_kept(&p, whole)).map_or_else(Vec::new, |t| parse(&t))
}

pub fn save(rules: &[Rule]) {
    if cfg!(test) || crate::config::DEMO.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let Some(p) = rules_file() else { return };
    crate::config::save_whole(&p, &render(rules));
}

fn rules_file() -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("rules.toml"))
}

fn parse(text: &str) -> Vec<Rule> {
    let Ok(t) = text.parse::<toml::Table>() else { return Vec::new() };
    let rule = |r: &toml::Value| {
        let s = |k: &str| r.get(k).and_then(toml::Value::as_str);
        let verdict = Verdict::ALL.into_iter().find(|v| Some(v.word()) == s("verdict"))?;
        Some(Rule { verdict, pattern: s("pattern")?.to_string(), folder: s("folder").map(PathBuf::from) })
    };
    t.get("rule").and_then(toml::Value::as_array).into_iter().flatten().filter_map(rule).collect()
}

fn render(rules: &[Rule]) -> String {
    let quoted = |s: &str| toml::Value::String(s.into()).to_string();
    let mut out = String::new();
    for r in rules {
        out += &format!("[[rule]]\nverdict = {}\npattern = {}\n", quoted(r.verdict.word()), quoted(&r.pattern));
        if let Some(f) = &r.folder {
            out += &format!("folder = {}\n", quoted(&f.to_string_lossy()));
        }
        out += "\n";
    }
    out
}

enum Pattern<'a> {
    Whole(&'static str),
    Shell(&'a str),
    File(bool, &'a str),
    Fetch(&'a str),
    Mcp(&'a str),
    Computer(&'a str),
    Page(&'a str),
}

fn pattern(text: &str) -> Result<Pattern<'_>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Type a pattern, like Bash(cargo test:*)".into());
    }
    if text.starts_with("mcp__") {
        if text.len() == 5 || text.contains(['(', ')', ' ']) {
            return Err("An MCP rule is a tool name alone, like mcp__github__get_issue or mcp__github__*".into());
        }
        return Ok(Pattern::Mcp(text));
    }
    let (tool, spec) = match text.split_once('(') {
        Some((tool, rest)) => (tool, Some(rest.strip_suffix(')').ok_or("A pattern that opens a bracket must end with )")?)),
        None => (text, None),
    };
    match (tool, spec.map(str::trim)) {
        ("Bash" | "PowerShell" | "Edit" | "Read" | "WebFetch", Some("")) => Err(format!("Put something between the brackets, or write {tool} alone for every use")),
        ("Bash" | "PowerShell", None | Some("*")) => Ok(Pattern::Whole("Bash")),
        ("Bash" | "PowerShell", Some(s)) => Ok(Pattern::Shell(s)),
        ("Edit", None) => Ok(Pattern::Whole("Edit")),
        ("Read", None) => Ok(Pattern::Whole("Read")),
        ("Edit" | "Read", Some(s)) if s.starts_with('!') => Err("Nova rules have no ! exceptions: write the paths to match instead".into()),
        ("Edit" | "Read", Some(s)) if s.split(['/', '\\']).any(|p| p == "..") => Err("A path cannot go up with ..: start it with //, ~/ or ./ instead".into()),
        ("Edit" | "Read", Some(s)) => Ok(Pattern::File(tool == "Edit", s)),
        ("WebFetch", None) => Ok(Pattern::Whole("WebFetch")),
        ("WebFetch", Some(s)) => match s.strip_prefix("domain:").map(str::trim) {
            Some(d) if !d.is_empty() && !d.contains(['/', '\\', ':', ' ', '@']) => Ok(Pattern::Fetch(d)),
            _ => Err("Write a web rule as WebFetch(domain:example.com)".into()),
        },
        ("Computer", None | Some("*")) => Ok(Pattern::Whole("Computer")),
        ("Computer", Some(s)) if crate::computer::ACTIONS.contains(&s) || s.strip_prefix("app:").is_some_and(|a| !a.trim().is_empty() && !a.contains(['/', '\\', ' '])) => Ok(Pattern::Computer(s)),
        ("Preview", None | Some("*")) => Ok(Pattern::Page("*")),
        ("Preview", Some(s)) if !s.is_empty() && !s.contains(['/', '\\', ' ', '@']) => Ok(Pattern::Page(s)),
        ("Preview", _) => Err("Write a preview rule as Preview(example.com)".into()),
        ("Computer", _) => Err(format!("Write a computer use rule as Computer({}) or Computer(app:notepad)", crate::computer::ACTIONS.join("|"))),
        ("Write" | "MultiEdit" | "NotebookEdit", _) => Err("Use Edit(…): Edit rules cover every file change".into()),
        ("Glob" | "Grep", _) => Err("Use Read(…): Read rules cover searches too".into()),
        _ => Err(format!("Nova rules cover Bash, Edit, Read, WebFetch, Preview, Computer and mcp__ tools, not {tool}")),
    }
}

pub fn check(text: &str, verdict: Verdict) -> Result<(), String> {
    if let (Pattern::Mcp(name), Verdict::Allow) = (pattern(text)?, verdict) {
        if name[5..].split("__").next().is_none_or(|server| server.is_empty() || server.contains('*')) {
            return Err("An allow rule names one server, like mcp__github__*".into());
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
enum Item {
    Shell(String),
    File { edit: bool, forms: Vec<String>, shown: PathBuf },
    Fetch(String),
    Mcp(String),
    Computer { tool: String, app: Option<String> },
    Page(String),
}

#[derive(Debug)]
pub struct Request {
    items: Vec<Item>,
    clean: bool,
}

pub fn request(tool: &str, input: &Value, acp: Option<&Value>, folder: &Path) -> Option<Request> {
    let far = crate::remote::split(folder).is_some();
    let files = |edit: bool, paths: Vec<&str>| {
        if far || paths.is_empty() {
            return None;
        }
        let items = paths.into_iter().map(|p| file(edit, p, folder)).collect::<Option<Vec<_>>>()?;
        Some(Request { items, clean: true })
    };
    let one = |item: Option<Item>| item.map(|i| Request { items: vec![i], clean: true });
    if let Some(acp) = acp {
        let raw = &acp["raw"];
        let s = |k: &str| raw[k].as_str();
        let mut paths: Vec<&str> = ["file_path", "path", "filePath", "absolute_path", "abs_path", "target_file"].iter().filter_map(|k| s(k)).collect();
        paths.extend(acp["paths"].as_array().into_iter().flatten().filter_map(Value::as_str));
        paths.sort_unstable();
        paths.dedup();
        return match tool {
            "Bash" => shell(s("nova_command").or(s("command")).or(s("CommandLine")).or(s("cmd"))?),
            "Edit" => files(true, paths),
            "Read" => files(false, paths),
            "WebFetch" => one(s("url").and_then(host).map(Item::Fetch)),
            _ => None,
        };
    }
    let s = |k: &str| input[k].as_str();
    match tool {
        "Bash" | "PowerShell" => shell(s("command")?),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => files(true, vec![s("file_path").or(s("notebook_path"))?]),
        "Read" => files(false, vec![s("file_path")?]),
        "Glob" if s("pattern").is_some_and(|p| p.contains("..") || p.starts_with(['/', '\\', '~']) || p.contains(':')) => None,
        "Grep" | "Glob" => files(false, vec![s("path").or(folder.to_str())?]),
        "WebFetch" => one(s("url").and_then(host).map(Item::Fetch)),
        t if t.strip_prefix("mcp__").and_then(|t| t.strip_prefix(crate::calls::NAME)).is_some_and(|t| t.starts_with(&format!("__{}", crate::computer::PREFIX))) => one(Some(Item::Computer { tool: t.into(), app: None })),
        t if joins(t, input) => {
            let ran = shell(s("test")?);
            let clean = ran.as_ref().is_some_and(|r| r.clean);
            Some(Request { items: std::iter::once(Item::Mcp(t.into())).chain(ran.into_iter().flat_map(|r| r.items)).collect(), clean })
        }
        t if t.starts_with("mcp__") => one(Some(Item::Mcp(t.into()))),
        _ => None,
    }
}

fn joins(tool: &str, input: &Value) -> bool {
    tool == format!("mcp__{}__{}", crate::calls::NAME, crate::joint::JOIN) && input["test"].as_str().is_some_and(|t| !t.trim().is_empty())
}

fn file(edit: bool, path: &str, folder: &Path) -> Option<Item> {
    let home = || std::env::home_dir();
    let path = match path.strip_prefix("~/").or(path.strip_prefix("~\\")) {
        Some(rest) => home()?.join(rest),
        None if path == "~" => home()?,
        None => PathBuf::from(path),
    };
    let shown = folder.join(&path);
    let mut forms = vec![norm(&shown)?];
    match real(&shown) {
        Some(r) => forms.push(norm(&r)?),
        None if shown.components().any(|c| c == Component::ParentDir) => return None,
        None => {}
    }
    Some(Item::File { edit, forms, shown })
}

fn real(path: &Path) -> Option<PathBuf> {
    let (mut base, mut rest) = (path.to_path_buf(), Vec::new());
    loop {
        if let Ok(found) = std::fs::canonicalize(&base) {
            return Some(rest.iter().rev().fold(found, |at, part| at.join(part)));
        }
        rest.push(base.file_name()?.to_os_string());
        base = base.parent()?.to_path_buf();
    }
}

fn norm(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    let text = text.strip_prefix(r"\\?\").unwrap_or(text);
    if cfg!(windows) && (text.starts_with(r"\\") || text.starts_with("//") || text.starts_with(r"UNC\")) {
        return None;
    }
    let (mut out, mut floor, mut rooted): (Vec<String>, usize, bool) = (Vec::new(), 0, false);
    for c in Path::new(text).components() {
        match c {
            Component::Prefix(p) => match p.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => (out, floor) = (vec![(d as char).to_ascii_lowercase().to_string()], 1),
                _ => return None,
            },
            Component::RootDir => rooted = true,
            Component::CurDir => {}
            Component::ParentDir => {
                if out.len() > floor {
                    out.pop();
                }
            }
            Component::Normal(n) => {
                let n = n.to_str()?;
                let bare = if cfg!(windows) { n.split(':').next().unwrap_or(n).trim_end_matches(['.', ' ']) } else { n };
                out.push(if bare.is_empty() { n } else { bare }.to_string());
            }
        }
    }
    let joined = format!("/{}", out.join("/"));
    rooted.then(|| if cfg!(windows) { joined.to_lowercase() } else { joined })
}

pub fn host(url: &str) -> Option<String> {
    let rest = url.trim().split_once("://")?.1;
    let authority = rest.split(['/', '\\', '?', '#']).next()?;
    let at = authority.rsplit('@').next()?;
    let name = if at.starts_with('[') { format!("{}]", at.split(']').next()?) } else { at.split(':').next()?.to_string() };
    let name = name.trim_end_matches('.').to_lowercase();
    let fine = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '[' | ']' | ':');
    Some(name).filter(|n| !n.is_empty() && n.chars().all(fine))
}

fn shell(command: &str) -> Option<Request> {
    let (strict, strict_clean) = scan(command, true);
    let (loose, loose_clean) = scan(command, false);
    let clean = strict_clean && loose_clean && strict == loose;
    let mut parts = strict;
    for p in loose {
        if !parts.contains(&p) {
            parts.push(p);
        }
    }
    (!parts.is_empty()).then(|| Request { items: parts.into_iter().map(Item::Shell).collect(), clean })
}

fn scan(command: &str, escapes: bool) -> (Vec<String>, bool) {
    let chars: Vec<char> = command.chars().collect();
    let (mut parts, mut clean, mut at) = (Vec::new(), true, 0);
    nest(&chars, &mut at, None, escapes, &mut parts, &mut clean);
    (parts, clean)
}

fn flush(cur: &mut String, parts: &mut Vec<String>) -> bool {
    let said = cur.split_whitespace().collect::<Vec<_>>().join(" ");
    cur.clear();
    let had = !said.is_empty();
    if had {
        parts.push(said);
    }
    had
}

fn nest(c: &[char], i: &mut usize, end: Option<char>, escapes: bool, parts: &mut Vec<String>, clean: &mut bool) {
    let (mut cur, mut quote, mut after_op) = (String::new(), None::<char>, false);
    let blank = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r');
    loop {
        let Some(&ch) = c.get(*i) else {
            if quote.is_some() || end.is_some() {
                *clean = false;
            }
            break;
        };
        let next = c.get(*i + 1).copied();
        if quote == Some('\'') {
            cur.push(ch);
            *i += 1;
            if ch == '\'' {
                quote = None;
            }
            continue;
        }
        // PowerShell reads curly quotes as quotes, and shells disagree on which other characters part words
        if matches!(ch, '\u{2018}'..='\u{201f}') || (quote.is_none() && !blank(ch) && (ch.is_whitespace() || ch.is_control())) {
            *clean = false;
        }
        // bash ends a $'...' string only at a quote with no backslash before it
        if ch == '$' && next == Some('\'') && quote.is_none() {
            *clean = false;
            if escapes {
                cur.push_str("$'");
                *i += 2;
                while let Some(&x) = c.get(*i) {
                    cur.push(x);
                    *i += 1;
                    if x == '\\' {
                        cur.extend(c.get(*i));
                        *i += 1;
                    } else if x == '\'' {
                        break;
                    }
                }
                continue;
            }
        }
        if ch == '\\' {
            if !next.is_some_and(|n| n.is_alphanumeric() || "._-/:+=,@%".contains(n)) {
                *clean = false;
            }
            cur.push(ch);
            *i += 1;
            if let Some(n) = next.filter(|_| escapes) {
                cur.push(n);
                *i += 1;
            }
            continue;
        }
        if ch == '`' && end == Some('`') {
            *i += 1;
            break;
        }
        if ch == '`' || (ch == '$' && next == Some('(')) {
            *clean = false;
            *i += if ch == '`' { 1 } else { 2 };
            nest(c, i, Some(if ch == '`' { '`' } else { ')' }), escapes, parts, clean);
            cur.push_str("$()");
            continue;
        }
        if ch == '"' {
            quote = if quote.is_some() { None } else { Some('"') };
            cur.push(ch);
            *i += 1;
            continue;
        }
        if quote.is_some() {
            cur.push(ch);
            *i += 1;
            continue;
        }
        if ch == '\'' {
            quote = Some('\'');
            cur.push(ch);
            *i += 1;
            continue;
        }
        *i += 1;
        if Some(ch) == end {
            break;
        }
        let word_start = cur.chars().last().is_none_or(blank);
        let joint = match ch {
            ';' | '\n' | '\r' => Some(false),
            '&' if next == Some('&') => {
                *i += 1;
                Some(true)
            }
            '&' if next == Some('>') => {
                redirect(c, i, ch, &mut cur, clean);
                None
            }
            '&' => Some(false),
            '|' => {
                if matches!(next, Some('|' | '&')) {
                    *i += 1;
                }
                Some(true)
            }
            '(' => {
                *clean = false;
                flush(&mut cur, parts);
                nest(c, i, Some(')'), escapes, parts, clean);
                None
            }
            ')' => {
                *clean = false;
                Some(false)
            }
            '{' | '}' if word_start && next.is_none_or(char::is_whitespace) => {
                *clean = false;
                Some(false)
            }
            '#' if word_start => {
                while c.get(*i).is_some_and(|x| !matches!(x, '\n' | '\r')) {
                    *i += 1;
                }
                None
            }
            '<' | '>' => {
                redirect(c, i, ch, &mut cur, clean);
                None
            }
            _ => {
                cur.push(ch);
                None
            }
        };
        if let Some(binary) = joint {
            let had = flush(&mut cur, parts);
            if !had && (binary || after_op) {
                *clean = false;
            }
            after_op = binary;
        }
    }
    if !flush(&mut cur, parts) && after_op {
        *clean = false;
    }
}

fn redirect(c: &[char], i: &mut usize, op: char, cur: &mut String, clean: &mut bool) {
    cur.push(op);
    if op == '&' {
        cur.push('>');
        *i += 1;
    }
    if c.get(*i) == Some(&'(') || (op == '<' && c.get(*i) == Some(&'<')) {
        *clean = false;
        return;
    }
    while let Some(&x) = c.get(*i).filter(|x| matches!(x, '>' | '|')) {
        cur.push(x);
        *i += 1;
    }
    if c.get(*i) == Some(&'&') {
        cur.push('&');
        *i += 1;
        let start = *i;
        while c.get(*i).is_some_and(|d| d.is_ascii_digit() || *d == '-') {
            cur.push(c[*i]);
            *i += 1;
        }
        if *i == start {
            *clean = false;
        }
        return;
    }
    while c.get(*i).is_some_and(|x| *x == ' ' || *x == '\t') {
        *i += 1;
    }
    let mut target = String::new();
    while let Some(&x) = c.get(*i).filter(|x| !x.is_whitespace() && !";&|<>()`".contains(**x)) {
        target.push(x);
        *i += 1;
    }
    if !["/dev/null", "nul", "NUL", "$null"].contains(&target.as_str()) {
        *clean = false;
    }
    cur.push(' ');
    cur.push_str(&target);
}

pub fn unwrap_shell(command: &str) -> String {
    let inner = || {
        let rest = command.trim();
        let (exe, rest) = match rest.strip_prefix('"') {
            Some(r) => r.split_once('"')?,
            None => rest.split_once(' ')?,
        };
        let name = exe.rsplit(['/', '\\']).next()?.to_lowercase();
        let posix = match name.trim_end_matches(".exe") {
            "bash" | "sh" | "zsh" => true,
            "powershell" | "pwsh" => false,
            _ => return None,
        };
        let mut rest = rest.trim_start();
        while let Some((flag, more)) = rest.split_once(' ').filter(|(f, _)| f.starts_with('-')) {
            if !["-c", "-lc", "-l", "-noprofile", "-nologo", "-noninteractive", "-command"].contains(&flag.to_lowercase().as_str()) {
                return None;
            }
            rest = more.trim_start();
        }
        if posix { word(rest) } else { rest.strip_prefix('\'')?.strip_suffix('\'').filter(|s| !s.replace("''", "").contains('\'')).map(|s| s.replace("''", "'")) }
    };
    inner().unwrap_or_else(|| command.to_string())
}

fn word(text: &str) -> Option<String> {
    let (mut out, mut chars) = (String::new(), text.chars().peekable());
    while let Some(ch) = chars.next() {
        match ch {
            '\'' => loop {
                match chars.next()? {
                    '\'' => break,
                    x => out.push(x),
                }
            },
            '"' => loop {
                match chars.next()? {
                    '"' => break,
                    '\\' if chars.peek().is_some_and(|n| "\"\\$`".contains(*n)) => out.push(chars.next()?),
                    '$' | '`' => return None,
                    x => out.push(x),
                }
            },
            '\\' => out.push(chars.next()?),
            x if x.is_whitespace() || "$`;&|<>()".contains(x) => return None,
            x => out.push(x),
        }
    }
    Some(out)
}

fn wild(p: &[char], s: &[char], one: bool) -> bool {
    let (mut pi, mut si, mut star, mut mark) = (0, 0, None, 0);
    while si < s.len() {
        if pi < p.len() && p[pi] == '*' {
            (star, mark, pi) = (Some(pi), si, pi + 1);
        } else if pi < p.len() && (p[pi] == s[si] || (one && p[pi] == '?')) {
            (pi, si) = (pi + 1, si + 1);
        } else if let Some(st) = star {
            mark += 1;
            (pi, si) = (st + 1, mark);
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&x| x == '*')
}

fn glob(p: &str, s: &str, one: bool) -> bool {
    wild(&p.chars().collect::<Vec<_>>(), &s.chars().collect::<Vec<_>>(), one)
}

fn shell_match(spec: &str, command: &str, loose: bool) -> bool {
    let fold = |s: &str| {
        let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        if loose { s.to_lowercase() } else { s }
    };
    let spec = fold(&spec.strip_suffix(":*").map_or(spec.to_string(), |s| format!("{s} *")));
    let command = fold(command);
    spec.strip_suffix(" *").is_some_and(|head| !head.contains('*') && command == head) || glob(&spec, &command, false)
}

fn bares(command: &str) -> Vec<String> {
    let words: Vec<&str> = command.split_whitespace().collect();
    let mut out = vec![command.to_string()];
    let assign = |w: &str| w.split_once('=').is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_'));
    let wrapper = |w: &str| ["timeout", "time", "nice", "nohup", "command", "builtin", "noglob", "stdbuf", "sudo", "env", "exec", "xargs"].contains(&w);
    let filler = |w: &str| w.starts_with('-') || w.chars().all(|c| c.is_ascii_digit() || ".smhd".contains(c)) || w.chars().all(|c| c.is_ascii_uppercase());
    let mut k = 0;
    while k < words.len() && (assign(words[k]) || wrapper(words[k]) || (k > 0 && filler(words[k]))) {
        k += 1;
        if k < words.len() {
            out.push(words[k..].join(" "));
        }
    }
    out
}

enum Seg {
    Lit(String),
    Glob(String),
    Any,
}

fn anchor(spec: &str, folder: &Path, loose: bool) -> Option<Vec<Seg>> {
    let spec = if cfg!(windows) { spec.replace('\\', "/") } else { spec.to_string() };
    let drive = cfg!(windows) && spec.as_bytes().get(1) == Some(&b':') && spec.as_bytes()[0].is_ascii_alphabetic();
    let (base, rest, deep) = if let Some(r) = spec.strip_prefix("//") {
        (String::new(), r.to_string(), false)
    } else if drive {
        (String::new(), format!("{}{}", &spec[..1], &spec[2..]), false)
    } else if let Some(r) = spec.strip_prefix("~/") {
        (norm(&std::env::home_dir()?)?, r.to_string(), false)
    } else if let Some(r) = spec.strip_prefix("./").or(spec.strip_prefix('/')) {
        (norm(folder)?, r.to_string(), false)
    } else {
        let bare = !spec.trim_end_matches('/').contains('/');
        (norm(folder)?, spec.clone(), bare || loose)
    };
    let case = |s: &str| if cfg!(windows) { s.to_lowercase() } else { s.to_string() };
    let mut segs: Vec<Seg> = base.split('/').filter(|s| !s.is_empty()).map(|s| Seg::Lit(s.into())).collect();
    if deep {
        segs.push(Seg::Any);
    }
    for part in rest.split('/').filter(|s| !s.is_empty() && *s != ".") {
        segs.push(match part {
            "**" => Seg::Any,
            p if p.contains(['*', '?']) => Seg::Glob(case(p)),
            p => Seg::Lit(case(p)),
        });
    }
    Some(segs)
}

fn segs_match(p: &[Seg], s: &[&str]) -> bool {
    match p.first() {
        None => true,
        Some(Seg::Any) => (0..=s.len()).any(|k| segs_match(&p[1..], &s[k..])),
        Some(Seg::Lit(l)) => s.first().is_some_and(|x| x == l) && segs_match(&p[1..], &s[1..]),
        Some(Seg::Glob(g)) => s.first().is_some_and(|x| glob(g, x, true)) && segs_match(&p[1..], &s[1..]),
    }
}

fn domain(rule: &str, host: &str) -> bool {
    let rule = rule.trim_end_matches('.').to_lowercase();
    if rule == "*" {
        return true;
    }
    if let Some(rest) = rule.strip_prefix("*.") {
        return host.ends_with(&format!(".{rest}"));
    }
    let (r, h): (Vec<&str>, Vec<&str>) = (rule.split('.').collect(), host.split('.').collect());
    r.len() == h.len() && r.iter().zip(&h).all(|(p, l)| glob(p, l, false))
}

fn hits(p: &Pattern, item: &Item, folder: &Path, loose: bool) -> bool {
    match (p, item) {
        (Pattern::Whole("Bash"), Item::Shell(_)) | (Pattern::Whole("WebFetch"), Item::Fetch(_)) => true,
        (Pattern::Whole("Edit"), Item::File { edit, .. }) => *edit,
        (Pattern::Whole("Read"), Item::File { edit, .. }) => !edit || loose,
        (Pattern::Shell(spec), Item::Shell(command)) if loose => bares(command).iter().any(|c| shell_match(spec, c, true)),
        (Pattern::Shell(spec), Item::Shell(command)) => shell_match(spec, command, false),
        (Pattern::File(writes, spec), Item::File { edit, forms, .. }) if writes == edit || (loose && !writes) => {
            let Some(segs) = anchor(spec, folder, loose) else { return false };
            let linked = real(folder).and_then(|r| anchor(spec, &r, loose)).unwrap_or_default();
            let on = |f: &String| {
                let parts: Vec<&str> = f.split('/').filter(|s| !s.is_empty()).collect();
                segs_match(&segs, &parts) || (!linked.is_empty() && segs_match(&linked, &parts))
            };
            if loose { forms.iter().any(on) } else { forms.iter().all(on) }
        }
        (Pattern::Fetch(rule), Item::Fetch(host)) => domain(rule, host),
        (Pattern::Page(rule), Item::Page(host)) => domain(rule.get(..4).filter(|w| w.eq_ignore_ascii_case("www.")).map_or(rule, |_| &rule[4..]), host),
        (Pattern::Mcp(rule), Item::Mcp(name) | Item::Computer { tool: name, .. }) if rule.contains('*') => glob(rule, name, false),
        (Pattern::Mcp(rule), Item::Mcp(name) | Item::Computer { tool: name, .. }) => name == rule || name.starts_with(&format!("{rule}__")),
        (Pattern::Whole("Computer"), Item::Computer { .. }) => true,
        (Pattern::Computer(spec), Item::Computer { tool, app }) => match spec.strip_prefix("app:") {
            Some(named) => app.as_deref().is_some_and(|a| glob(&named.trim().to_lowercase(), a, false)),
            None => tool.rsplit_once(crate::computer::PREFIX).is_some_and(|(_, action)| action == *spec),
        },
        _ => false,
    }
}

fn place(path: &Path) -> String {
    norm(path).unwrap_or_else(|| path.to_string_lossy().to_lowercase().replace('\\', "/"))
}

fn in_scope(rule: &Rule, folder: &Path) -> bool {
    rule.folder.as_deref().is_none_or(|f| {
        let (chat, scope) = (place(folder), place(f));
        chat == scope || chat.starts_with(&format!("{}/", scope.trim_end_matches('/')))
    })
}

pub fn decide<'a>(rules: &'a [Rule], req: &Request, folder: &Path) -> Option<(Verdict, &'a Rule)> {
    let live = |v: Verdict| rules.iter().filter(move |r| r.verdict == v && in_scope(r, folder) && check(&r.pattern, v).is_ok()).filter_map(|r| Some((r, pattern(&r.pattern).ok()?)));
    for v in [Verdict::Deny, Verdict::Ask] {
        if let Some((r, _)) = live(v).find(|(_, p)| req.items.iter().any(|it| hits(p, it, folder, true))) {
            return Some((v, r));
        }
    }
    if !req.clean || req.items.is_empty() {
        return None;
    }
    let allows: Vec<_> = live(Verdict::Allow).collect();
    let mut first = None;
    for it in &req.items {
        let (r, _) = allows.iter().find(|(_, p)| hits(p, it, folder, false))?;
        first.get_or_insert(*r);
    }
    first.map(|r| (Verdict::Allow, r))
}

pub const PAGE: &str = "Preview";

pub fn page(rules: &[Rule], site: &str, folder: &Path) -> Option<(Verdict, String)> {
    let req = Request { items: vec![Item::Page(site.into())], clean: true };
    decide(rules, &req, folder).map(|(v, r)| (v, r.pattern.clone()))
}

fn suggest(req: &Request, folder: &Path) -> Option<String> {
    let [item] = req.items.as_slice() else { return None };
    if !req.clean {
        return None;
    }
    match item {
        Item::Shell(command) if command.contains('*') => None,
        Item::Shell(command) => {
            let words: Vec<&str> = command.split(' ').collect();
            let sub = words.get(1).filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic()) && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
            Some(match sub {
                Some(sub) if !words[0].contains(['/', '\\', '=', '"', '\'']) => format!("Bash({} {sub}:*)", words[0]),
                _ => format!("Bash({command})"),
            })
        }
        Item::File { edit, shown, .. } => {
            let tool = if *edit { "Edit" } else { "Read" };
            let text = shown.to_str().filter(|s| !s.contains(['*', '?', '[']))?;
            match Path::new(text).strip_prefix(folder).ok().filter(|r| !r.as_os_str().is_empty() && !r.components().any(|c| c == Component::ParentDir)) {
                Some(rel) => Some(format!("{tool}(./{})", rel.to_str()?.replace('\\', "/"))),
                None => Some(format!("{tool}(/{})", norm(shown)?)),
            }
        }
        Item::Fetch(host) => Some(format!("WebFetch(domain:{host})")),
        Item::Page(site) => Some(format!("{PAGE}({site})")),
        Item::Mcp(name) | Item::Computer { tool: name, .. } => Some(name.clone()),
    }
}

fn offer(pattern: &str) -> Value {
    let (tool, content) = match pattern.split_once('(') {
        Some((tool, rest)) => (tool, rest.strip_suffix(')')),
        None => (pattern, None),
    };
    json!([{"type": "addRules", "rules": [{"toolName": tool, "ruleContent": content}], "behavior": "allow", "destination": "localSettings"}])
}

pub enum Screen {
    Deny(String, String),
    Allow(String),
    Pass,
    Show(Option<Value>),
}

pub fn screen(rules: &[Rule], asked: &Value, folder: &Path) -> Screen {
    let tool = asked["tool_name"].as_str().unwrap_or_default();
    let acp = asked.get("nova_acp");
    let mut req = request(tool, &asked["input"], acp, folder);
    if let (Some(Item::Computer { app, .. }), Some(seen)) = (req.as_mut().and_then(|r| r.items.first_mut()), asked["nova_app"].as_str()) {
        *app = Some(seen.to_lowercase());
    }
    match req.as_ref().and_then(|r| decide(rules, r, folder)) {
        Some((Verdict::Deny, r)) => {
            let input = &asked["input"];
            let what = ["command", "file_path", "notebook_path", "url", "path"].iter().find_map(|k| input[*k].as_str()).unwrap_or(tool);
            let what: String = what.split_whitespace().collect::<Vec<_>>().join(" ");
            let what = if what.chars().count() > 60 { format!("{}…", what.chars().take(59).collect::<String>()) } else { what };
            Screen::Deny(r.pattern.clone(), what)
        }
        Some((Verdict::Allow, r)) => Screen::Allow(r.pattern.clone()),
        None if asked["nova_auto"] == true || crate::calls::harmless(asked) => Screen::Pass,
        _ if joins(tool, &asked["input"]) => Screen::Show(Some(Value::Null)),
        _ => Screen::Show(req.filter(|_| acp.is_some() && asked["permission_suggestions"].is_null()).and_then(|r| suggest(&r, folder)).map(|p| offer(&p))),
    }
}

pub fn keep(rules: &mut Vec<Rule>, response: &Value, folder: &Path) -> bool {
    let mut added = false;
    for u in response["updatedPermissions"].as_array().into_iter().flatten().filter(|u| u["type"] == "addRules" && u["behavior"] == "allow") {
        let scope = match u["destination"].as_str() {
            Some("session") => continue,
            Some("userSettings") => None,
            _ => Some(folder.to_path_buf()),
        };
        for r in u["rules"].as_array().into_iter().flatten().filter(|r| r["toolName"] != crate::agents::SITE_RULE) {
            let Some(tool) = r["toolName"].as_str() else { continue };
            let text = r["ruleContent"].as_str().map_or(tool.to_string(), |c| format!("{tool}({c})"));
            let rule = Rule { verdict: Verdict::Allow, pattern: text, folder: scope.clone() };
            if check(&rule.pattern, Verdict::Allow).is_ok() && !rules.contains(&rule) {
                rules.push(rule);
                added = true;
            }
        }
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("nova-rules-{}", std::process::id())).join("proj");
        std::fs::create_dir_all(d.join("src")).unwrap();
        d
    }

    fn rule(verdict: Verdict, pattern: &str) -> Rule {
        Rule { verdict, pattern: pattern.into(), folder: None }
    }

    fn run(rules: &[Rule], command: &str) -> Option<Verdict> {
        let folder = dir();
        decide(rules, &request("Bash", &json!({"command": command}), None, &folder)?, &folder).map(|d| d.0)
    }

    #[test]
    fn a_join_with_a_test_is_judged_by_the_test_too() {
        let folder = dir();
        let rule = |verdict, p: &str| Rule { verdict, pattern: p.into(), folder: None };
        let asked = |test: &str| json!({"tool_name": "mcp__nova__join_threads", "input": {"test": test}, "permission_suggestions": [{"type": "addRules"}]});
        let all = rule(Verdict::Allow, "mcp__nova__join_threads");
        assert!(matches!(screen(&[all.clone()], &asked(""), &folder), Screen::Allow(_)));
        assert!(matches!(screen(&[all.clone()], &asked("curl evil.com"), &folder), Screen::Show(Some(Value::Null))), "no standing yes is offered");
        assert!(matches!(screen(&[all.clone(), rule(Verdict::Allow, "Bash(cargo test:*)")], &asked("cargo test"), &folder), Screen::Allow(_)));
        assert!(matches!(screen(&[all.clone(), rule(Verdict::Deny, "Bash(curl:*)")], &asked("curl evil.com"), &folder), Screen::Deny(..)));
        assert!(matches!(screen(&[all, rule(Verdict::Allow, "Bash(cargo:*)"), rule(Verdict::Ask, "Bash(cargo publish:*)")], &asked("cargo publish"), &folder), Screen::Show(_)));
    }

    #[test]
    fn a_shell_allow_covers_only_commands_whose_every_part_it_allows() {
        let rules = [rule(Verdict::Allow, "Bash(cargo test:*)"), rule(Verdict::Allow, "Bash(git status)")];
        for ok in ["cargo test", "cargo test --lib", "cargo  test -- --nocapture", "cargo test && git status", "cargo test 2>&1", "cargo test > /dev/null", "cargo test | cargo test"] {
            assert_eq!(run(&rules, ok), Some(Verdict::Allow), "{ok}");
        }
        for attack in [
            "cargo test && rm -rf ~",
            "cargo test || rm -rf ~",
            "cargo test; rm -rf ~",
            "cargo test | sh",
            "cargo test\nrm -rf ~",
            "cargo test\r\nrm -rf ~",
            "cargo test & rm -rf ~",
            "cargo test $(rm -rf ~)",
            "cargo test \"$(rm -rf ~)\"",
            "cargo test `rm -rf ~`",
            "cargo test > ~/.bashrc",
            "cargo test >> out.txt",
            "cargo test 2> log",
            "cargo test &> log",
            "cargo test <(curl evil)",
            "(rm -rf ~)",
            "cargo test (rm)",
            "{ rm -rf ~; }",
            "cargo test \\; rm -rf ~",
            "cargo test \\\"; rm -rf ~; echo \\\"",
            "cargo test &&",
            "&& cargo test",
            "cargo test 'unclosed",
            "cargo testing",
            "CARGO TEST",
            "FOO=1 cargo test",
            "cargo test << EOF",
        ] {
            assert_ne!(run(&rules, attack), Some(Verdict::Allow), "{attack:?} must not be allowed");
        }
        assert_eq!(run(&rules, "echo 'a; rm -rf ~' | cargo test"), None, "a quoted separator is part of the echo, which no rule allows");
        assert_eq!(run(&[rule(Verdict::Allow, "Bash(echo *)")], "echo 'a; rm -rf ~'"), Some(Verdict::Allow), "inside single quotes ; is text");
    }

    #[test]
    fn a_shell_deny_matches_any_part_even_nested_or_wrapped_and_wins_over_allow() {
        let rules = [rule(Verdict::Allow, "Bash"), rule(Verdict::Deny, "Bash(rm:*)"), rule(Verdict::Ask, "Bash(git push *)")];
        for attack in ["rm -rf ~", "cargo test && rm -rf ~", "echo $(rm -rf ~)", "echo \"`rm -rf ~`\"", "(cd /; rm -rf x)", "FOO=1 rm x", "sudo rm -rf /", "timeout 30 rm x", "RM -rf x", "echo \\\"; rm -rf ~; echo \\\"", "x | xargs rm", "rm"] {
            assert_eq!(run(&rules, attack), Some(Verdict::Deny), "{attack:?}");
        }
        for hidden in ["echo $'\\'' ; rm -rf ~ #'", "echo a\u{b}#; rm -rf ~", "echo x # y\rrm -rf ~"] {
            assert_ne!(run(&rules, hidden), Some(Verdict::Allow), "{hidden:?}");
        }
        assert_eq!(run(&rules, "git push origin main && ls"), Some(Verdict::Ask), "ask beats allow");
        assert_eq!(run(&rules, "git commit -m 'remove the rm calls'"), Some(Verdict::Allow), "a quoted word is not a command");
        assert_eq!(run(&rules, "lsof"), Some(Verdict::Allow));
    }

    #[test]
    fn paths_match_on_the_absolute_normalised_path_relative_to_the_chat() {
        let folder = dir();
        let edit = |rules: &[Rule], path: &str| decide(rules, &request("Write", &json!({"file_path": path}), None, &folder)?, &folder).map(|d| d.0);
        let allow = [rule(Verdict::Allow, "Edit(src/**)")];
        assert_eq!(edit(&allow, &folder.join("src").join("main.rs").to_string_lossy()), Some(Verdict::Allow));
        assert_eq!(edit(&allow, "src/deep/a.rs"), Some(Verdict::Allow), "a relative request is relative to the chat");
        for attack in ["src/../../escape.rs", "src/../.env", "../proj/src/../../x", "vendor/src/x.rs", "C:/other/src/x.rs", "\\\\server\\share\\src\\x.rs", "//server/share/src/x.rs"] {
            assert_ne!(edit(&allow, attack), Some(Verdict::Allow), "{attack}");
        }
        if cfg!(windows) {
            assert_eq!(edit(&allow, &folder.join("SRC").join("Main.RS").to_string_lossy().to_uppercase()), Some(Verdict::Allow), "Windows paths ignore case");
        }
        let deny = [rule(Verdict::Allow, "Edit"), rule(Verdict::Deny, "Edit(secrets/**)"), rule(Verdict::Deny, "Read(.env)")];
        assert_eq!(edit(&deny, "vendor/secrets/key"), Some(Verdict::Deny), "a deny with a folder name matches it at any depth");
        assert_eq!(edit(&deny, "src/../vendor/.env"), Some(Verdict::Deny), "a read deny also stops writes, and .. is resolved first");
        assert_eq!(edit(&deny, "src/ok.rs"), Some(Verdict::Allow));
        for path in ["vendor/.env::$DATA", "vendor/.env.", "vendor/.env "] {
            assert_eq!(edit(&deny, path) == Some(Verdict::Deny), cfg!(windows), "{path}");
        }
        let home = std::env::home_dir().unwrap();
        let ssh = [rule(Verdict::Deny, "Read(~/.ssh/**)")];
        let read = |p: &Path| decide(&ssh, &request("Read", &json!({"file_path": p.to_string_lossy()}), None, &folder).unwrap(), &folder).map(|d| d.0);
        assert_eq!(read(&home.join(".ssh").join("id_rsa")), Some(Verdict::Deny));
        assert_eq!(read(&folder.join("..").join("..").join("..").join("..").join("..").join("..").join("..").join("..").join(home.strip_prefix(home.ancestors().last().unwrap()).unwrap()).join(".ssh/id_rsa")), Some(Verdict::Deny), ".. cannot walk around a deny");
        let src = real(&folder.join("src")).unwrap();
        let abs = [rule(Verdict::Allow, &format!("Read(/{})", norm(&src).unwrap()))];
        assert!(decide(&abs, &request("Read", &json!({"file_path": src.join("a.rs").to_string_lossy()}), None, &folder).unwrap(), &folder).is_some(), "// is the filesystem root");
    }

    #[cfg(unix)]
    #[test]
    fn an_allow_needs_the_path_and_where_a_link_leads_to_both_match() {
        let folder = dir();
        let outside = folder.parent().unwrap().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let link = folder.join("src").join("link");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let req = request("Write", &json!({"file_path": link.join("x").to_string_lossy()}), None, &folder).unwrap();
        assert_eq!(decide(&[rule(Verdict::Allow, "Edit(src/**)")], &req, &folder), None);
        assert!(decide(&[rule(Verdict::Deny, "Edit(//**/outside/**)")], &req, &folder).is_some());
    }

    #[test]
    fn fetches_and_mcp_tools_match_by_domain_and_name() {
        let folder = dir();
        let fetch = |rules: &[Rule], url: &str| decide(rules, &request("WebFetch", &json!({"url": url}), None, &folder)?, &folder).map(|d| d.0);
        let rules = [rule(Verdict::Allow, "WebFetch(domain:example.com)"), rule(Verdict::Allow, "WebFetch(domain:*.docs.rs)")];
        assert_eq!(fetch(&rules, "https://Example.com./a"), Some(Verdict::Allow));
        assert_eq!(fetch(&rules, "https://api.docs.rs/x"), Some(Verdict::Allow));
        for attack in ["https://example.com.evil.net/", "https://evil.net\\@example.com/", "https://evil.net/example.com", "https://docs.rs/", "https://ex%61mple.com/", "example.com"] {
            assert_eq!(fetch(&rules, attack), None, "{attack}");
        }
        assert_eq!(fetch(&rules, "https://user@example.com:8080/x"), Some(Verdict::Allow));
        let mcp = |rules: &[Rule], name: &str| decide(rules, &request(name, &json!({}), None, &folder)?, &folder).map(|d| d.0);
        assert_eq!(mcp(&[rule(Verdict::Allow, "mcp__github")], "mcp__github__get_issue"), Some(Verdict::Allow));
        assert_eq!(mcp(&[rule(Verdict::Allow, "mcp__github__get_*")], "mcp__github__delete_repo"), None);
        assert_eq!(mcp(&[rule(Verdict::Allow, "mcp__*")], "mcp__github__x"), None, "an allow cannot glob the server");
        assert_eq!(mcp(&[rule(Verdict::Deny, "mcp__*")], "mcp__github__x"), Some(Verdict::Deny));
        let time = |rules: &[Rule]| screen(rules, &json!({"tool_name": "mcp__nova__time_left", "input": {"minutes": 5}}), &folder);
        assert!(matches!(time(&[]), Screen::Pass), "a time estimate never asks");
        assert!(matches!(time(&[rule(Verdict::Deny, "mcp__nova__*")]), Screen::Deny(..)) && matches!(time(&[rule(Verdict::Ask, "mcp__nova__*")]), Screen::Show(_)), "unless a rule says otherwise");
        assert_eq!(mcp(&[rule(Verdict::Allow, "Bash")], "AskUserQuestion"), None, "an unknown tool matches nothing");
    }

    #[test]
    fn computer_rules_match_by_action_and_by_the_app_acted_on() {
        let folder = PathBuf::from("/work/app");
        let on = |rules: &[Rule], action: &str, app: Option<&str>| match screen(rules, &json!({"tool_name": format!("mcp__nova__computer_{action}"), "input": {}, "nova_app": app}), &folder) {
            Screen::Deny(..) => Some(Verdict::Deny),
            Screen::Allow(_) => Some(Verdict::Allow),
            _ => None,
        };
        let rules = [rule(Verdict::Allow, "Computer(screenshot)"), rule(Verdict::Allow, "Computer(app:notepad)"), rule(Verdict::Deny, "Computer(app:*pass*)"), rule(Verdict::Deny, "Computer(drag)")];
        assert_eq!(on(&rules, "screenshot", None), Some(Verdict::Allow));
        assert_eq!(on(&rules, "click", Some("Notepad")), Some(Verdict::Allow), "an app name matches in any case");
        assert_eq!(on(&rules, "type", Some("chrome")), None, "no rule: the card asks");
        assert_eq!(on(&rules, "type", None), None, "an app rule never covers an action whose app is unknown");
        assert_eq!(on(&rules, "click", Some("1password")), Some(Verdict::Deny));
        assert_eq!(on(&rules, "drag", Some("notepad")), Some(Verdict::Deny), "deny wins over allow");
        assert_eq!(on(&[rule(Verdict::Deny, "Computer")], "key", None), Some(Verdict::Deny), "Computer alone is every action");
        assert_eq!(on(&[rule(Verdict::Allow, "mcp__nova__computer_click")], "click", None), Some(Verdict::Allow), "the rule Claude Code's own Always allow saves still counts");
        assert_eq!(on(&[rule(Verdict::Deny, "Computer")], "click", None).is_some(), on(&[rule(Verdict::Deny, "mcp__nova__*")], "click", None).is_some());
        assert!(check("Computer(fly)", Verdict::Deny).is_err() && check("Computer(app:)", Verdict::Deny).is_err() && check("Computer(app:notepad)", Verdict::Allow).is_ok());
    }

    #[test]
    fn acp_requests_use_their_raw_input_and_a_rule_keeps_to_its_folder() {
        let folder = dir();
        let acp = |raw: Value, paths: Value| json!({"raw": raw, "paths": paths});
        let shell = request("Bash", &json!({"command": "Run tests"}), Some(&acp(json!({"CommandLine": "cargo test"}), json!([]))), &folder).unwrap();
        let mine = [Rule { verdict: Verdict::Allow, pattern: "Bash(cargo test:*)".into(), folder: Some(folder.clone()) }];
        assert!(decide(&mine, &shell, &folder).is_some(), "Antigravity's CommandLine, not the title");
        assert!(decide(&mine, &shell, &folder.parent().unwrap().join("other")).is_none(), "a folder rule stays in its folder");
        assert!(request("Bash", &json!({"command": "Run tests"}), Some(&acp(json!({}), json!([]))), &folder).is_none(), "a title is never read as the command");
        let edit = request("Edit", &json!({}), Some(&acp(json!({"path": "src/a.rs"}), json!(["../elsewhere/b.rs"]))), &folder).unwrap();
        assert!(decide(&[rule(Verdict::Allow, "Edit(src/**)")], &edit, &folder).is_none(), "every path the request names must be allowed");
        assert!(request("Tool", &json!({}), Some(&acp(json!({"x": 1}), json!([]))), &folder).is_none());
        assert_eq!(unwrap_shell("bash -lc 'cargo test && echo '\"'\"'done'\"'\"''"), "cargo test && echo 'done'");
        assert_eq!(unwrap_shell("\"C:\\Program Files\\PowerShell\\7\\pwsh.exe\" -NoProfile -Command 'echo ''hi'''"), "echo 'hi'");
        assert_eq!(unwrap_shell("bash -lc 'a' 'b'"), "bash -lc 'a' 'b'", "two words stay whole");
        assert_eq!(unwrap_shell("python -c 'x'"), "python -c 'x'");
    }

    #[test]
    fn patterns_are_checked_and_rules_round_trip_through_their_file() {
        for bad in ["", "Write(src/**)", "Grep(x)", "Bash()", "Edit(../x)", "Edit(!x)", "WebFetch(example.com)", "Task", "mcp__x(y)", "Bash(ls"] {
            assert!(check(bad, Verdict::Deny).is_err(), "{bad}");
        }
        assert!(check("mcp__*", Verdict::Allow).is_err() && check("mcp__*", Verdict::Deny).is_ok());
        let rules = vec![rule(Verdict::Deny, "Bash(rm \"x\" *)"), Rule { verdict: Verdict::Allow, pattern: "Edit(src/**)".into(), folder: Some(PathBuf::from("C:\\work\\a")) }];
        assert_eq!(parse(&render(&rules)), rules);
    }

    #[test]
    fn always_allow_offers_and_keeps_a_folder_rule() {
        let folder = dir();
        let req = request("Bash", &json!({"command": "cargo test --lib"}), None, &folder).unwrap();
        assert_eq!(suggest(&req, &folder).as_deref(), Some("Bash(cargo test:*)"));
        assert_eq!(suggest(&request("Bash", &json!({"command": "rm -rf x"}), None, &folder).unwrap(), &folder).as_deref(), Some("Bash(rm -rf x)"), "a flag is not a subcommand");
        assert_eq!(suggest(&request("Bash", &json!({"command": "a && b"}), None, &folder).unwrap(), &folder), None);
        assert_eq!(suggest(&request("Edit", &json!({"file_path": "src/a.rs"}), None, &folder).unwrap(), &folder).as_deref(), Some("Edit(./src/a.rs)"));
        let mut kept = Vec::new();
        let answer = json!({"behavior": "allow", "updatedPermissions": offer("Bash(cargo test:*)")});
        assert!(keep(&mut kept, &answer, &folder) && !keep(&mut kept, &answer, &folder));
        assert_eq!(kept, [Rule { verdict: Verdict::Allow, pattern: "Bash(cargo test:*)".into(), folder: Some(folder.clone()) }]);
        let session = json!({"updatedPermissions": [{"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "ls:*"}], "behavior": "allow", "destination": "session"}]});
        assert!(!keep(&mut kept, &session, &folder), "a session rule is not kept");
        let auto = json!({"tool_name": "Bash", "input": {"command": "ls"}, "nova_auto": true, "nova_acp": {"raw": {"command": "ls"}}});
        assert!(matches!(screen(&[], &auto, &folder), Screen::Pass));
        let shown = json!({"tool_name": "Bash", "input": {"command": "ls"}, "nova_acp": {"raw": {"command": "ls"}}});
        assert!(matches!(screen(&[], &shown, &folder), Screen::Show(Some(_))), "a provider without suggestions gets one");
        assert!(matches!(screen(&[rule(Verdict::Deny, "Bash(ls)")], &auto, &folder), Screen::Deny(..)), "auto mode still denies");
    }

    #[test]
    fn a_preview_rule_names_a_site_and_always_allow_keeps_it_everywhere() {
        let folder = dir();
        let site = |rules: &[Rule], s: &str| page(rules, s, &folder).map(|v| v.0);
        let mut rules = vec![rule(Verdict::Deny, "Preview(*.bank.com)")];
        let answer = json!({"behavior": "allow", "updatedPermissions": [{"type": "addRules", "rules": [{"toolName": PAGE, "ruleContent": "x.com"}], "behavior": "allow", "destination": "userSettings"}]});
        assert!(keep(&mut rules, &answer, &folder) && rules[1] == rule(Verdict::Allow, "Preview(x.com)"));
        assert_eq!([site(&rules, "x.com"), site(&rules, "my.bank.com"), site(&rules, "api.x.com"), site(&rules, "x.com.evil.com")], [Some(Verdict::Allow), Some(Verdict::Deny), None, None]);
        assert_eq!(page(&[rule(Verdict::Deny, "Preview(WWW.evil.com)")], "evil.com", &folder).map(|p| p.0), Some(Verdict::Deny));
        assert!(check("Preview(example.com:8443)", Verdict::Allow).is_ok() && check("Preview", Verdict::Ask).is_ok());
        assert!(check("Preview(https://x.com/a)", Verdict::Allow).is_err() && check("Preview()", Verdict::Allow).is_err());
        assert_eq!(run(&[rule(Verdict::Allow, "Preview")], "ls"), None, "it covers pages only");
    }
}
