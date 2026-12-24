use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::rc::Rc;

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
const OPEN: [&str; 15] = ["Active work", "Temporary folders", "No folder", "Nova", "Claude", "Claude Code", "Codex", "New chat", "New agent", "Untitled", "Settings", "Chat", "Project", "Folder", "Main login"];
const ENDS_WORD: [&str; 7] = [" \u{B7} ", ": ", ", ", "\n", "\t", "\"", "\u{2026}"];
const ENDS: [&str; 7] = [" \u{B7} ", ": ", ". ", ", ", "; ", " (", " && "];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Chat,
    Project,
    Folder,
    Account,
    Server,
}

const WORDS: [&str; 5] = ["Chat", "Project", "Folder", "Account", "Server"];

#[derive(Default)]
struct State {
    on: bool,
    why: String,
    names: HashMap<String, String>,
    firsts: HashMap<String, Vec<String>>,
    counts: [usize; 5],
    accounts: Vec<String>,
    user: Vec<String>,
    memo: [HashMap<u64, Option<Rc<str>>>; 2],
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
        std::mem::replace(&mut s.on, on) != on
    })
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

pub fn learn(kind: Kind, name: &str) {
    STATE.with_borrow_mut(|s| if s.on { s.learn(kind, name) });
}

pub fn learn_folder(kind: Kind, folder: &Path) {
    if let Some(name) = folder.file_name().filter(|_| on()) {
        learn(kind, &name.to_string_lossy());
    }
}

pub fn shown(text: &str) -> Cow<'_, str> {
    masked(text, 0, State::chrome)
}

pub fn read(text: &str) -> Cow<'_, str> {
    masked(text, 1, |s, t| s.starred(t, false))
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
    let digits = |w: &&str| text.strip_prefix(*w).and_then(|r| r.strip_prefix(' ')).map_or(0, |r| r.bytes().take_while(u8::is_ascii_digit).count());
    WORDS.iter().map(|w| (w, digits(&w))).find(|d| d.1 > 0).map_or(0, |(w, n)| w.len() + 1 + n)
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
    let from = token.find('=').filter(|&i| crate::report::SECRET_NAMES.iter().any(|n| token[..i].to_lowercase().contains(n))).map(|i| i + 1).filter(|&i| i < token.len());
    from.or_else(|| {
        let starts = std::iter::once(0).chain(token.char_indices().filter(|c| !c.1.is_alphanumeric()).map(|(i, c)| i + c.len_utf8()));
        starts.filter(|&i| token.len() - i >= KEY_LEAST).find(|&i| crate::report::SECRETS.iter().any(|p| token[i..].starts_with(p)))
    }).map(|i| (i, token.len()))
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
        if name.chars().count() < 2 || self.names.contains_key(name) || OPEN.contains(&name) || stand_in(name) == name.len() {
            return;
        }
        let k = kind as usize;
        self.counts[k] += 1;
        let as_shown = format!("{} {}", WORDS[k], self.counts[k]);
        let flat = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let first = name.lines().next().unwrap_or_default().trim_end().to_string();
        for form in [name.to_string(), flat, first] {
            let from = form.find(char::is_alphanumeric).unwrap_or(0);
            let lead = form[from..][..word_len(&form[from..])].to_string();
            if form.chars().count() > 1 && !self.names.contains_key(&form) {
                let list = self.firsts.entry(lead).or_default();
                list.push(form.clone());
                list.sort_by_key(|n| std::cmp::Reverse(n.len()));
                self.names.insert(form, as_shown.clone());
            }
        }
        if kind == Kind::Account {
            self.accounts.push(name.to_string());
        }
        self.memo.iter_mut().for_each(HashMap::clear);
    }

    fn known(&self, text: &str, at: usize) -> Option<(usize, usize, &str)> {
        let list = self.firsts.get(&text[at..][..word_len(&text[at..])])?;
        list.iter().find_map(|name| {
            let lead = name.find(char::is_alphanumeric).unwrap_or(0);
            let from = at.checked_sub(lead)?;
            let end = from + name.len();
            let whole = !name.ends_with(char::is_alphanumeric) || !text.get(end..)?.starts_with(char::is_alphanumeric);
            let plain = name.contains(char::is_alphabetic) || (from == 0 && end == text.len());
            let word = name.bytes().all(|b| b.is_ascii_lowercase()) && self.names[name].starts_with(WORDS[Kind::Chat as usize]);
            let alone = || (from == 0 || ENDS_WORD.iter().any(|e| text[..from].ends_with(e))) && (end == text.len() || ENDS_WORD.iter().any(|e| text[end..].starts_with(e)));
            (text.get(from..end) == Some(name.as_str()) && whole && plain && (!word || alone())).then(|| (from, end, self.names[name].as_str()))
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
            return self.names[parts[i]].clone() + &tail(i);
        }
        let i = parts.len() - 1 - usize::from(file && parts.len() > 1);
        self.learn(Kind::Folder, parts[i]);
        let name = self.names.get(parts[i]).cloned().unwrap_or_else(|| HIDDEN.into());
        name + &tail(i)
    }

    fn chrome(&mut self, text: &str) -> String {
        let (mut out, mut i) = (String::with_capacity(text.len()), 0);
        while let Some(c) = text[i..].chars().next() {
            let edge = !text[..i].ends_with(|p: char| p.is_alphanumeric());
            let skip = if edge { stand_in(&text[i..]) } else { 0 };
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
                    out.push_str(self.names.get(&word).map_or(HIDDEN, String::as_str));
                    i += to;
                    continue;
                }
                if let Some((from, to)) = secret(word).filter(|m| m.0 == 0 || word[..m.0].ends_with('=')) {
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
                if self.user.iter().any(|u| u == own) {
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
            let long = stem.chars().count() >= CUT && stand_in(stem) == 0;
            self.names.iter().filter(|(n, _)| long && n.len() > stem.len() && n.starts_with(stem)).min_by_key(|(n, _)| (n.len(), *n)).map(|(_, s)| format!("{}{s}", &text[..from]))
        };
        find(0).or_else(|| find(from)).unwrap_or(text)
    }

    fn starred(&self, text: &str, grid: bool) -> String {
        let mut spans: Vec<(usize, usize)> = Vec::new();
        let mut i = 0;
        while i < text.len() {
            let word = token(&text[i..]);
            if word.is_empty() {
                i += text[i..].chars().next().map_or(1, char::len_utf8);
                continue;
            }
            spans.extend(email(word).into_iter().chain(secret(word)).map(|(a, b)| (i + a, i + b)));
            for home in ["Users\\", "Users/", "home/"] {
                for (k, _) in word.match_indices(home) {
                    let from = k + home.len();
                    let from = from + word[from..].bytes().take_while(|b| *b == b'\\').count();
                    let n = word[from..].find(|c: char| is_sep(c) || c == ':').unwrap_or(word.len() - from);
                    let led = word[..k].ends_with(is_sep);
                    spans.extend((led && n > 0 && &word[from..from + n] != "Shared").then_some((i + from, i + from + n)));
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_with(names: &[(Kind, &str)]) {
        set(ALWAYS, None);
        names.iter().for_each(|n| learn(n.0, n.1));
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
        assert_eq!(shown("Fix the login page"), "Chat 1");
        assert_eq!(shown("Fix the login page for ann: a question"), "Chat 2: a question");
        assert_eq!(shown("zebra-shop · Opus 5.5 · Auto"), "Project 1 · Opus 5.5 · Auto");
        assert_eq!(shown("In .quokka and zebra-shop"), "In Folder 1 and Project 1");
        assert_eq!(shown("zebra-shops"), "zebra-shops");
        learn(Kind::Chat, "tokens");
        assert_eq!((shown("5M tokens \u{B7} 3 files"), shown("Subagent: tokens")), ("5M tokens \u{B7} 3 files".into(), "Subagent: Chat 3".into()), "a plain word only where it stands alone");
        learn(Kind::Folder, "Active work");
        learn(Kind::Server, "yak-box");
        assert_eq!((shown("Active work"), shown("In .quokka (yak-box)")), ("Active work".into(), "In Folder 1 (Server 1)".into()));
        set("off", None);
        assert_eq!(shown("zebra-shop"), "zebra-shop");
        on_with(&[(Kind::Chat, "Another"), (Kind::Project, "zebra-shop")]);
        assert_eq!((shown("zebra-shop"), shown("Chat 1"), shown("Another")), ("Project 1".into(), "Chat 1".into(), "Chat 4".into()));
        assert_eq!(shown(&shown("Fix the login page")), "Chat 1", "masking twice changes nothing");
        assert_eq!(shown("Fix the login pa\u{2026}"), "Chat 1", "a title cut short by its caller");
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
            assert_eq!(shown(text), want, "{text}");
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
