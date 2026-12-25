use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::rc::Rc;
use std::sync::LazyLock;

pub const ALWAYS: &str = "always";
pub const SHARING: &str = "sharing";
#[cfg(windows)]
pub const MODES: &[(&str, &str)] = &[("When sharing", SHARING), ("Always", ALWAYS), ("Off", "off")];
#[cfg(not(windows))]
pub const MODES: &[(&str, &str)] = &[("Always", ALWAYS), ("Off", "off")];
pub const DEFAULT: &str = if cfg!(windows) { SHARING } else { "off" };
pub const HIDDEN: &str = "\u{2022}\u{2022}\u{2022}\u{2022}";
const MEMO: usize = 8192;
const CUT: usize = 8;
const KEY_LEAST: usize = 12;
const TIE: char = '\u{A0}';
const OWN: &str = include_str!(concat!(env!("OUT_DIR"), "/words.txt"));
const ENDS: [&str; 7] = [" \u{B7} ", ": ", ". ", ", ", "; ", " (", " && "];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Chat,
    Project,
    Folder,
    Account,
    Server,
    Branch,
    Title,
    Label,
    Milestone,
}

const WORDS: [&str; 9] = ["Chat", "Project", "Folder", "Account", "Server", "Branch", "Title", "Label", "Milestone"];
const LABELS: [&str; 9] = ["bug", "documentation", "duplicate", "enhancement", "good first issue", "help wanted", "invalid", "question", "wontfix"];
const SAFE: [&str; 6] = ["true", "false", "null", "none", "nil", "undefined"];
const SHARED: [&str; 6] = ["main", "master", "develop", "dev", "HEAD", "trunk"];

static OWN_WORDS: LazyLock<HashSet<&str>> = LazyLock::new(|| OWN.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect());

struct Seat {
    label: Rc<str>,
    name: String,
}

#[derive(Default)]
struct State {
    on: bool,
    turns: u32,
    why: String,
    seats: [HashMap<String, Seat>; 9],
    real: HashMap<Rc<str>, String>,
    names: HashMap<String, Rc<str>>,
    firsts: HashMap<String, Vec<String>>,
    counts: [usize; 9],
    accounts: Vec<String>,
    user: Vec<String>,
    memo: [HashMap<u64, Option<Rc<str>>>; 3],
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub fn set(mode: &str, sharing: Option<&str>) -> bool {
    STATE.with_borrow_mut(|s| {
        let on = mode == ALWAYS || (mode == SHARING && sharing.is_some());
        s.why = match sharing.filter(|_| mode != ALWAYS) {
            Some(who) => format!("Private details are hidden: {who}"),
            None => "Private details are hidden: privacy mode is set to Always".into(),
        };
        if s.user.is_empty() {
            s.user = crate::report::names();
        }
        s.turns += u32::from(on && !s.on);
        std::mem::replace(&mut s.on, on) != on
    })
}

pub fn turns() -> u32 {
    STATE.with_borrow(|s| s.turns)
}

pub fn on() -> bool {
    STATE.with_borrow(|s| s.on)
}

pub fn why() -> String {
    STATE.with_borrow(|s| s.why.clone())
}

pub fn stamp() -> usize {
    STATE.with_borrow(|s| if s.on { 1 + s.accounts.len() } else { 0 })
}

#[derive(Clone, Copy)]
pub enum Name<'a> {
    Text(Kind, &'a str, &'a str),
    Dir(&'a Path),
}

impl Name<'_> {
    pub fn mark(self, seen: u64) -> u64 {
        let bytes = match self {
            Name::Text(_, _, name) => name.as_bytes(),
            Name::Dir(path) => path.as_os_str().as_encoded_bytes(),
        };
        (seen.rotate_left(7) ^ bytes.as_ptr() as u64 ^ (bytes.len() as u64) << 48).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    pub fn learn(self) {
        match self {
            Name::Text(kind, key, name) => _ = named(kind, key, name),
            Name::Dir(path) => path.file_name().into_iter().for_each(|n| _ = folder(&n.to_string_lossy())),
        }
    }
}

pub fn named<'a>(kind: Kind, key: &str, name: &'a str) -> Cow<'a, str> {
    STATE.with_borrow_mut(|s| {
        let bare = name.trim();
        if !s.on || bare.is_empty() || s.real.contains_key(bare) {
            return name.into();
        }
        s.seat(kind, if key.is_empty() { bare } else { key }, bare).to_string().into()
    })
}

pub fn chat<'a>(id: &str, title: &'a str) -> Cow<'a, str> {
    named(Kind::Chat, id, title)
}

pub fn agent(a: &crate::agents::Agent) -> Cow<'_, str> {
    chat(&a.id, &a.title)
}

pub fn project(name: &str) -> Cow<'_, str> {
    named(Kind::Project, "", name)
}

pub fn folder(name: &str) -> Cow<'_, str> {
    named(Kind::Folder, "", name)
}

pub fn account(name: &str) -> Cow<'_, str> {
    named(Kind::Account, "", name)
}

pub fn server(name: &str) -> Cow<'_, str> {
    named(Kind::Server, "", name)
}

pub fn branch(name: &str) -> Cow<'_, str> {
    if SHARED.contains(&name) { name.into() } else { named(Kind::Branch, "", name) }
}

pub fn title(text: &str) -> Cow<'_, str> {
    named(Kind::Title, "", text)
}

pub fn label(name: &str) -> Cow<'_, str> {
    if LABELS.iter().any(|l| l.eq_ignore_ascii_case(name)) { name.into() } else { named(Kind::Label, "", name) }
}

pub fn milestone(name: &str) -> Cow<'_, str> {
    named(Kind::Milestone, "", name)
}

pub fn seat_of(id: &str) -> Option<String> {
    STATE.with_borrow(|s| s.seats[Kind::Chat as usize].get(id).map(|seat| seat.label.to_string()))
}

pub fn repo(name: &str) -> String {
    name.split_once('/').map_or_else(|| project(name).into_owned(), |(owner, repo)| format!("{}/{}", account(owner), project(repo)))
}

pub fn dir(path: &Path) -> String {
    path.file_name().map_or_else(|| place(path), |n| folder(&n.to_string_lossy()).into_owned())
}

pub fn place(path: &Path) -> String {
    let real = path.display().to_string();
    if real.trim_matches(['~', '/', '\\']).is_empty() {
        return real;
    }
    STATE.with_borrow_mut(|s| if s.on { s.path(&real) } else { real })
}

pub fn file(path: &str) -> String {
    if path.contains(is_sep) { place(Path::new(path)) } else { path.into() }
}

pub fn unmasked(text: &str) -> String {
    STATE.with_borrow(|s| {
        let (mut out, mut i) = (String::with_capacity(text.len()), 0);
        while let Some(c) = text[i..].chars().next() {
            let n = stand_in(&text[i..]);
            match s.real.get(&text[i..i + n]) {
                Some(real) => out.push_str(real),
                None => out.push(c),
            }
            i += if s.real.contains_key(&text[i..i + n]) { n } else { c.len_utf8() };
        }
        out
    })
}

pub fn splits(text: &str, at: usize) -> bool {
    (0..at).rev().take(24).filter(|&i| text.is_char_boundary(i)).any(|i| {
        let n = stand_in(&text[i..]);
        i + n > at && text[i..i + n].contains(TIE)
    })
}

pub fn shown(text: &str) -> Cow<'_, str> {
    masked(text, 0, State::chrome)
}

pub fn read(text: &str) -> Cow<'_, str> {
    masked(text, 1, |s, t| s.starred(t, false))
}

pub fn held(text: &str) -> Cow<'_, str> {
    if on() && STATE.with_borrow(|s| s.names.contains_key(text.trim())) {
        return "*".repeat(text.chars().count()).into();
    }
    masked(text, 2, |s, t| s.starred(t, true))
}

pub fn grid(text: &str) -> Cow<'_, str> {
    if !on() {
        return text.into();
    }
    STATE.with_borrow_mut(|s| s.starred(text, true)).into()
}

fn masked(text: &str, slot: usize, make: impl Fn(&mut State, &str) -> String) -> Cow<'_, str> {
    STATE.with_borrow_mut(|s| {
        if !s.on || text.len() < 2 {
            return text.into();
        }
        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        let key = h.finish();
        if let Some(known) = s.memo[slot].get(&key) {
            return known.as_ref().map_or(text.into(), |k| k.to_string().into());
        }
        let out = make(s, text);
        let changed = out != text;
        if s.memo[slot].len() >= MEMO {
            s.memo[slot].clear();
        }
        s.memo[slot].insert(key, changed.then(|| out.as_str().into()));
        if changed { out.into() } else { text.into() }
    })
}

fn word_len(text: &str) -> usize {
    text.find(|c: char| !c.is_alphanumeric()).unwrap_or(text.len())
}

fn stand_in(text: &str) -> usize {
    let digits = |r: &str| r.bytes().take_while(u8::is_ascii_digit).count();
    let tied = |w: &&str| Some(*text.strip_prefix(*w)?.chars().next().filter(|c| matches!(*c, ' ' | TIE)).as_ref()?);
    WORDS.iter().find_map(|w| tied(w).map(|c| (w.len() + c.len_utf8(), digits(&text[w.len() + c.len_utf8()..])))).filter(|d| d.1 > 0).map_or(0, |d| d.0 + d.1)
}

fn within(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(i, _)| !text[..i].ends_with(char::is_alphanumeric) && !text[i + name.len()..].starts_with(char::is_alphanumeric))
}

fn own(name: &str) -> bool {
    let mut words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).peekable();
    words.peek().is_some() && words.all(|w| OWN_WORDS.contains(w)) && within(OWN, name)
}

fn plain(name: &str) -> bool {
    let n = name.chars().count();
    n > 1 && (name.contains(char::is_alphabetic) || !name.is_ascii() || n > 3) && !own(name)
}

fn token(text: &str) -> &str {
    let end = text.find(|c: char| c.is_whitespace() || "\"'`<>()[]{},;|\u{2026}".contains(c)).unwrap_or(text.len());
    text[..end].trim_end_matches(['.', ':', '!', '?'])
}

fn email(token: &str) -> Option<(usize, usize)> {
    let at = token.find('@').filter(|&a| a > 0)?;
    let from = token[..at].rfind(|c: char| !(c.is_alphanumeric() || "._%+-".contains(c))).map_or(0, |i| i + token[i..].chars().next().map_or(1, char::len_utf8));
    let to = at + 1 + token[at + 1..].find(|c: char| !(c.is_alphanumeric() || ".-".contains(c))).unwrap_or(token.len() - at - 1);
    (from < at && to > at + 1).then_some((from, to))
}

fn secret(token: &str) -> Option<(usize, usize)> {
    let starts = std::iter::once(0).chain(token.char_indices().filter(|c| !c.1.is_alphanumeric()).map(|(i, c)| i + c.len_utf8()));
    starts.filter(|&i| token.len() - i >= KEY_LEAST).find(|&i| crate::report::SECRETS.iter().any(|p| token[i..].starts_with(p))).map(|i| (i, token.len()))
}

fn secrets(text: &str) -> Vec<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let mut spans = Vec::new();
    let value = |from: usize| {
        let gap = text[from..].len() - text[from..].trim_start_matches([' ', '"', '\'']).len();
        let quoted = text[from..from + gap].contains(['"', '\'']);
        let rest = &text[from + gap..];
        let end = rest.find(|c: char| if quoted { matches!(c, '"' | '\'' | '\n') } else { c.is_whitespace() || "\"'`,;)}]<>".contains(c) }).unwrap_or(rest.len());
        (from + gap, from + gap + end, quoted)
    };
    for name in crate::report::SECRET_NAMES.iter().chain(&["access_key", "private_key", "pass", "pwd"]) {
        let short = matches!(name.trim_start_matches('_'), "pass" | "pwd");
        for (at, _) in lower.match_indices(name) {
            let tail = at + name.len();
            let word = lower[..at].rfind(|c: char| !(c.is_ascii_alphanumeric() || "_-".contains(c))).map_or(0, |i| i + lower[i..].chars().next().map_or(1, char::len_utf8));
            let flag = lower[word..].starts_with("--");
            let end = tail + lower[tail..].find(|c: char| !(c.is_ascii_alphanumeric() || "_-".contains(c))).unwrap_or(lower.len() - tail);
            let mut rest = lower[end..].trim_start_matches(['"', '\'']);
            if !rest.starts_with(['=', ':']) {
                rest = rest.trim_start_matches(' ');
            }
            let after = lower.len() - rest.len();
            let sign = rest.chars().next().filter(|c| matches!(c, '=' | ':'));
            let (from, to, quoted) = value(if sign.is_some() { after + 1 } else { end });
            let said = &text[from..to];
            let key = &lower[word..end];
            let joined = key.trim_start_matches('-').contains(['_', '-']);
            let bare = said.trim_end_matches(['.', '!', '?', ':']);
            let number = bare.starts_with(|c: char| c.is_ascii_digit()) && bare.trim_end_matches(['k', 'K', 'm', 'M', '%']).bytes().all(|b| b.is_ascii_digit() || b".,_".contains(&b));
            let counts = number && (*name == "token" && (!key.ends_with("token") || key.contains("max")) || key == "pass");
            let prose = sign == Some(':') && !quoted && !joined && rest[1..].starts_with(' ') && bare.chars().all(char::is_alphabetic);
            let place = key == "pwd" && (said.starts_with(['/', '~', '$']) || said.get(1..2) == Some(":"));
            let other = short && (tail != end || !(name.starts_with('_') || at == word || lower[..at].ends_with('-')) || sign == Some(':') && !joined);
            if counts || prose || place || other || SAFE.contains(&bare.to_ascii_lowercase().as_str()) {
                continue;
            }
            let sure = quoted || sign == Some('=') || flag || short || name.starts_with("pass") || said.bytes().any(|b| b.is_ascii_digit());
            let long = if sign == Some(':') && !quoted { 4 } else { 1 };
            if (sign.is_some() || flag) && said.len() >= long && sure && !said.starts_with("--") && (sign != Some(':') || !rest.starts_with("::")) {
                spans.push((from, to));
            }
        }
    }
    for word in ["bearer ", "basic "] {
        for (at, _) in lower.match_indices(word) {
            let (from, to, _) = value(at + word.len());
            let said = text[from..to].trim_end_matches(['.', ':', '!', '?']);
            let asked = said.len() >= 4 && lower[..at].trim_end_matches([' ', ':', '=', '"', '\'', '\\']).ends_with("authorization");
            let keyed = if word == "basic " {
                let plain = crate::agents::acp::unbase64(said);
                let alphabet = said.trim_end_matches('=').bytes().all(|b| b.is_ascii_alphanumeric() || b"+/-_".contains(&b));
                said.len() >= 8 && alphabet && (plain.iter().all(|b| (b' '..=b'~').contains(b)) || plain.contains(&b':') && std::str::from_utf8(&plain).is_ok())
            } else {
                said.len() >= 8 && said.bytes().any(|b| b.is_ascii_digit()) || said.len() >= KEY_LEAST && said.chars().skip(1).any(|c| c.is_ascii_uppercase() || "._".contains(c))
            };
            spans.extend((asked || keyed).then_some((from, to)));
        }
    }
    for (at, _) in lower.match_indices(['?', '&']) {
        let Some((name, rest)) = lower[at + 1..].split_once('=') else { continue };
        if matches!(name, "key" | "sig" | "auth") || name.ends_with("signature") && !name.contains(char::is_whitespace) {
            let from = lower.len() - rest.len();
            let end = rest.find(|c: char| c.is_whitespace() || "&#\"'`<>()[]{},;|".contains(c)).unwrap_or(rest.len());
            spans.extend((end > 0).then_some((from, from + end)));
        }
    }
    for (at, _) in lower.match_indices("hooks.slack") {
        let link = token(&text[at..]);
        spans.extend(link.match_indices('/').nth(1).filter(|m| m.0 + 1 < link.len()).map(|m| (at + m.0 + 1, at + link.len())));
    }
    for (at, _) in text.match_indices("://") {
        let host = &text[at + 3..];
        let host = &host[..host.find(|c: char| c.is_whitespace() || "/\"'`<>".contains(c)).unwrap_or(host.len())];
        spans.extend(host.rfind('@').filter(|&e| host[..e].contains(':')).map(|e| (at + 3, at + 3 + e)));
    }
    spans.sort();
    spans.dedup_by(|b, a| b.0 <= a.1 && { a.1 = a.1.max(b.1); true });
    spans
}

fn is_sep(c: char) -> bool {
    c == '/' || c == '\\'
}

fn path_len(text: &str) -> usize {
    let b = text.as_bytes();
    let slash = |k: usize| b.get(k).is_some_and(|&c| c == b'/' || c == b'\\');
    let drive = b[0].is_ascii_alphabetic() && b.get(1) == Some(&b':') && slash(2);
    let share = text.starts_with("\\\\");
    let cut = text.starts_with('\u{2026}') && token(&text['\u{2026}'.len_utf8()..]).contains(is_sep);
    let root = b[0] == b'/' && token(text).matches('/').count() > 1 && !text.starts_with("//");
    let home = b[0] == b'~' && slash(1);
    if !(drive || share || cut || root || home) {
        return 0;
    }
    let hard = text.find(['\t', '\n', '"', '\'', '`', '<', '>', '|', '*']).unwrap_or(text.len());
    let end = ENDS.iter().filter_map(|e| text[..hard].find(e)).min().unwrap_or(hard);
    let body = text[..end].trim_end_matches([' ', '.', ')', ',']);
    let last = body.rfind(is_sep).map_or(0, |i| i + 1);
    match body[last..].find(' ') {
        Some(gap) if end < text.len() || last + gap == 0 => last + gap.max(1),
        _ => body.len(),
    }
}

impl State {
    fn learn(&mut self, kind: Kind, name: &str) {
        let name = name.trim().trim_end_matches('\u{2026}').trim_end();
        if !name.is_empty() && !self.real.contains_key(name) && !self.names.contains_key(name) {
            self.seat(kind, name, name);
        }
    }

    fn seat(&mut self, kind: Kind, key: &str, name: &str) -> Rc<str> {
        let k = kind as usize;
        if let Some(seat) = self.seats[k].get(key).filter(|s| s.name == name) {
            return seat.label.clone();
        }
        let known = self.seats[k].get(key).map(|s| s.label.clone());
        let twin = || self.names.get(name).filter(|l| !matches!(kind, Kind::Chat | Kind::Label | Kind::Milestone) && !l.starts_with(WORDS[Kind::Chat as usize])).cloned();
        let label = known.or_else(twin).unwrap_or_else(|| {
            self.counts[k] += 1;
            format!("{}{TIE}{}", WORDS[k], self.counts[k]).into()
        });
        self.seats[k].insert(key.into(), Seat { label: label.clone(), name: name.into() });
        self.real.insert(label.clone(), name.into());
        if kind == Kind::Label {
            return label;
        }
        let flat = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let first = name.lines().next().unwrap_or_default().trim_end().to_string();
        for form in [name.to_string(), flat, first] {
            if self.names.contains_key(&form) {
                continue;
            }
            if plain(&form) {
                let from = form.find(char::is_alphanumeric).unwrap_or(0);
                let lead = form[from..][..word_len(&form[from..])].to_string();
                let list = self.firsts.entry(lead).or_default();
                list.push(form.clone());
                list.sort_by_key(|n| std::cmp::Reverse(n.len()));
                self.memo.iter_mut().for_each(HashMap::clear);
            }
            self.names.insert(form, label.clone());
        }
        if kind == Kind::Account && plain(name) {
            self.accounts.push(name.to_string());
        }
        label
    }

    fn known(&self, text: &str, at: usize) -> Option<(usize, usize, &str)> {
        let list = self.firsts.get(&text[at..][..word_len(&text[at..])])?;
        list.iter().find_map(|name| {
            let lead = name.find(char::is_alphanumeric).unwrap_or(0);
            let from = at.checked_sub(lead)?;
            let end = from + name.len();
            let whole = !name.ends_with(char::is_alphanumeric) || !text.get(end..)?.starts_with(char::is_alphanumeric);
            (text.get(from..end) == Some(name.as_str()) && whole).then(|| (from, end, &*self.names[name]))
        })
    }

    fn path(&mut self, path: &str) -> String {
        let sep = path.chars().find(|c| is_sep(*c)).unwrap_or('/');
        let parts: Vec<&str> = path.split(is_sep).filter(|p| !p.is_empty() && !matches!(*p, "~" | "." | "..")).filter(|p| !p.ends_with(':')).collect();
        let Some(last) = parts.last() else { return path.into() };
        let file = last.rsplit_once('.').is_some_and(|(stem, ext)| !stem.is_empty() && (1..=5).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric()));
        let at = parts.iter().rposition(|p| self.names.contains_key(*p));
        let tail = |i: usize| if file && i + 1 < parts.len() { format!("{sep}{last}") } else { String::new() };
        if let Some(i) = at {
            return self.names[parts[i]].to_string() + &tail(i);
        }
        let i = parts.len() - 1 - usize::from(file && parts.len() > 1);
        self.learn(Kind::Folder, parts[i]);
        let name = self.names.get(parts[i]).map_or(HIDDEN.to_string(), |n| n.to_string());
        name + &tail(i)
    }

    fn chrome(&mut self, text: &str) -> String {
        if let Some(name) = self.names.get(text.trim()).filter(|_| plain(text.trim())) {
            return name.to_string();
        }
        let hidden = secrets(text);
        let (mut out, mut i) = (String::with_capacity(text.len()), 0);
        while let Some(c) = text[i..].chars().next() {
            if let Some(end) = hidden.iter().find(|s| s.0 == i).map(|s| s.1) {
                out.push_str(HIDDEN);
                i = end;
                continue;
            }
            let edge = !text[..i].ends_with(|p: char| p.is_alphanumeric());
            let skip = if edge { stand_in(&text[i..]) } else { 0 };
            let skip = if skip > 0 && !text[i..i + skip].contains(TIE) && self.known(text, i).is_some_and(|k| k.1 > i + skip) { 0 } else { skip };
            if skip > 0 {
                out.push_str(&text[i..i + skip]);
                i += skip;
                continue;
            }
            let start = i == 0 || !text[..i].ends_with(|p: char| p.is_alphanumeric() || "/\\:._-~<".contains(p));
            let n = if start { path_len(&text[i..]) } else { 0 };
            if n > 0 {
                let shown = self.path(&text[i..i + n]);
                out.push_str(&shown);
                i += n;
                continue;
            }
            if edge && c.is_alphanumeric() {
                let word = token(&text[i..]);
                if text[..i].chars().next_back().is_none_or(|p| !"@._%+-".contains(p)) && let Some((from, to)) = email(word).filter(|m| m.0 == 0) {
                    let word = word[from..to].to_string();
                    self.learn(Kind::Account, &word);
                    out.push_str(self.names.get(&word).map_or(HIDDEN, |n| n));
                    i += to;
                    continue;
                }
                if let Some((from, to)) = secret(word).filter(|m| m.0 == 0) {
                    out.push_str(&word[..from]);
                    out.push_str(HIDDEN);
                    i += to;
                    continue;
                }
                if let Some((from, to, name)) = self.known(text, i) {
                    out.truncate(out.len().saturating_sub(i - from));
                    out.push_str(name);
                    i = to;
                    continue;
                }
                let own = &text[i..i + word_len(&text[i..])];
                if self.user.iter().any(|u| u.eq_ignore_ascii_case(own)) {
                    out.push_str("User");
                    i += own.len();
                    continue;
                }
                out.push_str(own);
                i += own.len();
                continue;
            }
            out.push(c);
            i += c.len_utf8();
        }
        self.uncut(out)
    }

    fn uncut(&self, text: String) -> String {
        let Some(body) = text.strip_suffix('\u{2026}') else { return text };
        let from = [" \u{B7} ", ": ", "\t", "\n", ", "].iter().filter_map(|s| body.rfind(s).map(|i| i + s.len())).max().unwrap_or(0);
        let find = |from: usize| {
            let stem = body[from..].trim();
            let long = stem.chars().count() >= CUT && stand_in(stem) != stem.len();
            self.names.iter().filter(|(n, _)| long && plain(n) && n.len() > stem.len() && n.starts_with(stem)).min_by_key(|(n, _)| (n.len(), *n)).map(|(_, s)| format!("{}{s}", &text[..from]))
        };
        find(0).or_else(|| find(from)).unwrap_or(text)
    }

    fn starred(&self, text: &str, grid: bool) -> String {
        let mut spans = secrets(text);
        let mut i = 0;
        while i < text.len() {
            let word = token(&text[i..]);
            if word.is_empty() {
                i += text[i..].chars().next().map_or(1, char::len_utf8);
                continue;
            }
            spans.extend(email(word).into_iter().chain(secret(word)).map(|(a, b)| (i + a, i + b)));
            let low = word.to_ascii_lowercase();
            for home in ["users\\", "users/", "home/"] {
                for (k, _) in low.match_indices(home) {
                    let from = k + home.len();
                    let from = from + word[from..].bytes().take_while(|b| *b == b'\\').count();
                    let n = word[from..].find(|c: char| is_sep(c) || c == ':').unwrap_or(word.len() - from);
                    let led = word[..k].ends_with(is_sep);
                    spans.extend((led && n > 0 && !word[from..from + n].eq_ignore_ascii_case("shared")).then_some((i + from, i + from + n)));
                }
            }
            i += word.len();
        }
        if grid {
            let mut at = 0;
            while at < text.len() {
                let n = word_len(&text[at..]);
                if n == 0 {
                    at += text[at..].chars().next().map_or(1, char::len_utf8);
                    continue;
                }
                spans.extend(self.known(text, at).map(|k| (k.0, k.1)));
                at += n;
            }
        }
        for name in &self.accounts {
            let whole = |a: usize| !text[..a].ends_with(char::is_alphanumeric) && !text[a + name.len()..].starts_with(char::is_alphanumeric);
            spans.extend(text.match_indices(name.as_str()).filter(|m| whole(m.0)).map(|m| (m.0, m.0 + name.len())));
        }
        cover(text, spans, grid)
    }
}

fn cover(text: &str, mut spans: Vec<(usize, usize)>, grid: bool) -> String {
    if spans.is_empty() {
        return text.into();
    }
    spans.sort();
    let (mut out, mut at) = (String::with_capacity(text.len()), 0);
    for (from, to) in spans {
        if to <= at {
            continue;
        }
        let from = from.max(at);
        out.push_str(&text[at..from]);
        let n = if grid { text[from..to].chars().count() } else { to - from };
        out.extend(std::iter::repeat_n('*', n));
        at = to;
    }
    out + &text[at..]
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mask {
    on: bool,
    accounts: Vec<String>,
    user: Vec<String>,
}

pub fn mask() -> Mask {
    STATE.with_borrow(|s| if s.on { Mask { on: true, accounts: s.accounts.clone(), user: s.user.clone() } } else { Mask::default() })
}

impl Mask {
    pub fn text(&self, text: &str) -> String {
        if self.on {
            return State { accounts: self.accounts.clone(), user: self.user.clone(), ..State::default() }.starred(text, false);
        }
        let (mut spans, mut i) = (secrets(text), 0);
        while i < text.len() {
            let word = token(&text[i..]);
            spans.extend(secret(word).map(|(a, b)| (i + a, i + b)));
            i += if word.is_empty() { text[i..].chars().next().map_or(1, char::len_utf8) } else { word.len() };
        }
        cover(text, spans, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_with(names: &[(Kind, &str)]) {
        set(ALWAYS, None);
        names.iter().for_each(|n| learn(n.0, n.1));
    }

    fn learn(kind: Kind, name: &str) {
        STATE.with_borrow_mut(|s| s.learn(kind, name));
    }

    fn told(text: &str) -> String {
        shown(text).replace(TIE, " ")
    }

    #[test]
    fn only_the_chosen_setting_hides_and_sharing_waits_for_a_program() {
        for (mode, sharing, hides) in [(SHARING, None, false), (SHARING, Some("Google Chrome is sharing your screen"), true), (ALWAYS, None, true), ("off", Some("OBS is open"), false)] {
            set(mode, sharing);
            assert_eq!((on(), shown("ann@example.com") != "ann@example.com"), (hides, hides), "{mode} {sharing:?}");
        }
        set(SHARING, Some("OBS is open"));
        assert!(why().ends_with("OBS is open"));
        assert!(!set(SHARING, Some("OBS is open")) && set("off", None), "says only when it turned");
    }

    #[test]
    fn a_name_keeps_one_stand_in_and_tells_rows_apart() {
        on_with(&[(Kind::Project, "zebra-shop"), (Kind::Chat, "Fix the login page"), (Kind::Chat, "Fix the login page for ann"), (Kind::Folder, ".quokka")]);
        assert_eq!(told("Fix the login page"), "Chat 1");
        assert_eq!(told("Fix the login page for ann: a question"), "Chat 2: a question");
        assert_eq!(told("zebra-shop · Opus 5.5 · Auto"), "Project 1 · Opus 5.5 · Auto");
        assert_eq!(told("In .quokka and zebra-shop"), "In Folder 1 and Project 1");
        assert_eq!(told("zebra-shops"), "zebra-shops");
        learn(Kind::Server, "yak-box");
        assert_eq!(told("In .quokka (yak-box)"), "In Folder 1 (Server 1)");
        set("off", None);
        assert_eq!(told("zebra-shop"), "zebra-shop");
        on_with(&[(Kind::Chat, "Another quokka"), (Kind::Project, "zebra-shop")]);
        assert_eq!((told("zebra-shop"), told("Another quokka")), ("Project 1".into(), "Chat 3".into()));
        assert_eq!(shown(&shown("Fix the login page")), shown("Fix the login page"), "masking twice changes nothing");
        assert_eq!(told("Fix the login pa\u{2026}"), "Chat 1", "a title cut short by its caller");
    }

    #[test]
    fn a_name_of_any_shape_is_masked_by_what_it_is() {
        set(ALWAYS, None);
        let words = ["Project 5 layoffs", "Chat 2 with Dr Smith", "Chat 2", "2027", "192.168.4.20", "\u{1F389}", "X", "7", "Auto", "High", "agents", "Projects", "Memory", "qqword"];
        for (i, name) in words.into_iter().enumerate() {
            let bare = |t: Cow<str>| t.replace(|c: char| c.is_ascii_digit(), "");
            for (said, word) in [(chat(&format!("c{i}"), name), "Chat"), (project(name), "Project"), (folder(name), "Folder"), (server(name), "Server"), (account(name), "Account")] {
                assert!(bare(said.clone()) == format!("{word}{TIE}") || WORDS.iter().any(|w| bare(said.clone()) == format!("{w}{TIE}")), "{name}: {said}");
                assert_eq!(shown(&said), said, "a stand-in is never read as a name");
            }
        }
        for (text, gone) in [("Server: SSH 192.168.4.20 \u{B7} ~", "192"), ("Edit: 192.168.4.20", "192"), ("Delete 2027?", "2027"), ("Deleted qqword", "qqword"), ("About Project 5 layoffs", "layoffs"), ("Chat 2 with Dr Smith is done", "Smith"), ("Deleted 192.168.4.20", "192")] {
            assert!(!shown(text).contains(gone), "{text}: {}", shown(text));
        }
        for own in ["Auto", "High", "agents", "Projects", "Memory", "Manage \u{B7} Projects", "Effort: High", "Ask agents"] {
            assert_eq!(shown(own), own, "Nova's own words stay");
        }
    }

    #[test]
    fn a_renamed_chat_keeps_its_number_and_shared_branches_their_names() {
        set(ALWAYS, None);
        let first = chat("c1", "Old title").into_owned();
        chat("c2", "Other");
        assert_eq!(chat("c1", "New title"), first);
        assert_eq!((shown("Old title and New title"), chat("c3", "Other") == chat("c2", "Other")), (format!("{first} and {first}").into(), false));
        assert_eq!((&*branch("main"), told(&branch("ann/secret"))), ("main", "Branch 1".into()));
        assert_eq!(unmasked(&format!("{first}!")), "New title!");
    }

    #[test]
    fn secrets_in_every_common_shape_are_hidden() {
        set(ALWAYS, None);
        for text in ["ANTHROPIC_API_KEY: qqsecret1", "{\"api_key\": \"qqsecret\"}", "Authorization: Bearer qqsecret0123", "mysql --password qqsecret", "--password=qqsecret", "sk_live_qqsecret0123456789", "postgres://ann:qqsecret@db.example.com/x", "DB_PASSWORD='qqsecret two'", "DB_PASS=qqsecret", "DB_PWD=qqsecret", "db-pass: qqsecret", "export MYSQL_PWD=\"qqsecret\"", "Server=db;Pwd=qqsecret;", "https://api.example.com/v1/x?a=1&key=qqsecret&b=2", "see https://example.com/x?key=qqsecret.", "https://x.blob.example.com/c?sig=qqsecret%3D", "https://hooks.slack.com/services/T00qqsecret/B00qqsecret/qqsecretqqsecret", "https://hooks.slack.com/workflows/qqsecret/x", "ya29.qqsecret-abc_def", "Authorization: Basic cXE6qqsecret", "curl -H 'Authorization: Basic qqsecret'", "Password: qqsecret1", "password:qqsecret", "db_password: qqsecret", "c:\\users\\qqsecret\\x.txt"] {
            assert!(!shown(text).contains("qqsecret"), "{}", shown(text));
            let read = read(text);
            assert!(!read.contains("qqsecret") && read.len() == text.len(), "{read}");
            assert!(!grid(text).contains("qqsecret"), "{}", grid(text));
        }
        for text in ["5M tokens: 3 files", "Tokens: 12k", "token count", "std::token::Kind", "Basic settings of the app", "The password field is empty", "basic understanding of it", "Basic Understanding, basic JavaScript and basic TypeScript", "a bearer certificate is", "Max tokens=4096", "max_tokens: 4096, max_token=128000", "token_count=1234", "Password: required", "Password: required.", "password: optional, token: null, secret=none", "12 pass: 12, pass=12", "bypass=on, compass=north", "mkdir -p docs", "ssh -p 2222", "monkey=1 & key words"] {
            assert_eq!((&*shown(text), &*read(text)), (text, text));
        }
        assert_eq!(read("PWD=/srv/app"), "PWD=/srv/app");
        let basic = "try basic dXNlcjpwYXNz now";
        assert_eq!(read(basic), "try basic ************ now", "a real value needs no header");
        assert!(read("https://a.b/x?key=abc&page=2").ends_with("?key=***&page=2"));
    }

    #[test]
    fn text_of_any_alphabet_after_a_secret_word_never_breaks_the_mask() {
        on_with(&[]);
        for word in ["bearer ", "Basic ", "Authorization: Bearer ", "password=", "Password: ", "DB_PASS=", "pwd=", "-p", "--token ", "x?key=", "&sig=", "https://hooks.slack.com/", "://a:", "sk-", "ya29.", "a@", "C:\\Users\\", "/home/"] {
            for odd in ["é", "日", "🎉", "ß", "İ", "\u{301}", "…", "\u{A0}"] {
                for text in [format!("{word}{}", odd.repeat(40)), format!("{}{word}{odd}", odd.repeat(3)), format!("{word}a{odd}1{odd}.{odd}"), format!("{word}\"{odd}")] {
                    read(&text);
                    held(&text);
                }
            }
        }
    }

    #[test]
    fn labels_logins_and_milestones_are_masked_and_the_default_labels_stay() {
        on_with(&[]);
        assert_eq!((label("bug"), label("Good first issue")), ("bug".into(), "Good first issue".into()));
        assert_eq!((told(&label("acme-merger")), told(&milestone("Q3 layoffs"))), ("Label 1".into(), "Milestone 1".into()));
        assert_eq!(told("Fix acme-merger before Q3 layoffs"), "Fix acme-merger before Milestone 1", "a label is an ordinary word elsewhere");
    }

    #[test]
    fn paths_emails_and_keys_lose_what_is_private() {
        on_with(&[(Kind::Project, "zebra")]);
        for (text, want) in [
            ("C:\\Users\\ann\\work\\zebra", "Project 1"),
            ("C:\\Users\\ann\\work\\zebra\\src\\main.rs", "Project 1\\main.rs"),
            ("Open /home/ann/My Things/zebra", "Open Project 1"),
            ("~/work/zebra/a.md: saved", "Project 1/a.md: saved"),
            ("Mail ann.b+x@example.com now", "Mail Account 1 now"),
            ("joe@devbox", "Account 2"),
            ("key sk-ant-REDACTED", "key \u{2022}\u{2022}\u{2022}\u{2022}"),
            ("API_TOKEN=hunter22", "API_TOKEN=\u{2022}\u{2022}\u{2022}\u{2022}"),
            ("/compact or and/or 5/10", "/compact or and/or 5/10"),
            ("https://github.com/x/zebra/pull/5", "https://github.com/x/Project 1/pull/5"),
        ] {
            assert_eq!(told(text), want, "{text}");
        }
        let unknown = shown("Could not open D:\\Secret Plans\\Budget\\q3.xlsx");
        assert!(!unknown.contains("Secret") && !unknown.contains("Budget") && unknown.ends_with("\\q3.xlsx"), "{unknown}");
        assert_eq!(shown("D:\\Secret Plans\\Budget"), shown("Budget"), "one folder keeps one stand-in");
    }

    #[test]
    fn messages_keep_their_words_and_length() {
        on_with(&[(Kind::Project, "zebra"), (Kind::Chat, "Fix it now"), (Kind::Account, "ann-lee")]);
        let text = "Fix it now in C:\\Users\\Zo\u{eb}\\zebra as ann-lee, mail a@b.co, key ghp_0123456789abcdef and /home/ann/x";
        let read = read(text).into_owned();
        assert_eq!(read, "Fix it now in C:\\Users\\****\\zebra as *******, mail ******, key ******************** and /home/***/x");
        assert_eq!(read.len(), text.len(), "selections and links keep their places");
        let cells = grid("C:\\Users\\Zo\u{eb}\\zebra> ls").into_owned();
        assert_eq!(cells, "C:\\Users\\***\\*****> ls");
    }
}
