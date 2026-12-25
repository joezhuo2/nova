use std::path::PathBuf;

const LINES: usize = 20;
const BYTES: usize = 64 << 10;
const FRAMES: usize = 30;
const LEFT_OUT: &str = "(the rest is left out: it may quote a chat or a file)";
const REASONS: [&str; 7] = ["rate limit", "overloaded", "authentication", "usage limit", "timed out", "prompt is too long", "the agent stopped in the middle of a turn"];
const PLAIN: [&str; 3] = ["Could not start the update installer", "Update check failed", "Update download failed"];
pub const SECRETS: [&str; 19] = ["sk-", "sk_live_", "sk_test_", "rk_live_", "whsec_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_", "glpat-", "xox", "AKIA", "AIza", "eyJ", "npm_", "hf_", "ya29."];
pub const SECRET_NAMES: [&str; 9] = ["token", "secret", "password", "passwd", "api_key", "apikey", "api-key", "_pass", "_pwd"];

pub fn names() -> Vec<String> {
    let home = std::env::home_dir().and_then(|h| Some(h.file_name()?.to_string_lossy().into_owned()));
    ["USERNAME", "USER", "COMPUTERNAME", "HOSTNAME"].iter().filter_map(|k| std::env::var(k).ok()).chain(home).filter(|n| n.chars().count() > 1).collect()
}

fn path_at(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    (0..b.len()).find(|&i| {
        let edge = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b"/\\:._-~<".contains(&b[i - 1]));
        let slash = |k: usize| b.get(k).is_some_and(|c| b"/\\".contains(c));
        let drive = b[i].is_ascii_alphabetic() && b.get(i + 1) == Some(&b':') && slash(i + 2);
        let share = b[i] == b'\\' && b.get(i + 1) == Some(&b'\\');
        let root = b[i] == b'/' && b.get(i + 1).is_some_and(|c| !c.is_ascii_whitespace());
        let home = (b[i] == b'~' && slash(i + 1)) || b[i..].starts_with(b"$HOME") || b[i] == b'%' && slash(s[i + 1..].find('%').map_or(usize::MAX, |k| i + k + 2));
        edge && (drive || share || root || home || s.get(i..i + 7).is_some_and(|f| f.eq_ignore_ascii_case("file://")))
    })
}

fn secret(word: &str) -> bool {
    let known = SECRETS.iter().any(|p| word.starts_with(p));
    let mixed = word.len() >= 20 && word.bytes().any(|b| b.is_ascii_digit()) && word.bytes().any(|b| b.is_ascii_alphabetic());
    known || mixed
}

fn word(w: &str, hidden: &mut bool, names: &[String]) -> String {
    let lower = w.to_lowercase();
    let named = SECRET_NAMES.iter().filter_map(|n| lower.find(n)).min();
    let (was, bearer) = (std::mem::take(hidden), lower.contains("bearer") || lower.contains("basic") || lower.contains("authorization"));
    if bearer || named.is_some() {
        *hidden = w.ends_with([':', '=']) || bearer || !w.contains([':', '=']);
        return if *hidden { w.to_string() } else { "<secret>".into() };
    }
    if was || w.split(|c: char| !(c.is_ascii_alphanumeric() || "_-+".contains(c))).any(secret) {
        return "<secret>".into();
    }
    if w.contains('@') {
        return "<email>".into();
    }
    let mut out = String::new();
    for part in w.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let bare = part.trim_end_matches(|c: char| !c.is_alphanumeric());
        let own = !bare.is_empty() && names.iter().any(|n| n.to_lowercase() == bare.to_lowercase());
        out += &if own { format!("<user>{}", &part[bare.len()..]) } else { part.to_string() };
    }
    out
}

pub fn scrub(text: &str, names: &[String]) -> String {
    let line = |l: &str| {
        let mut l = l.to_string();
        for n in names.iter().filter(|n| n.contains(|c: char| !c.is_alphanumeric())) {
            while let Some(at) = l.to_lowercase().find(&n.to_lowercase()).filter(|&at| l.is_char_boundary(at) && l.is_char_boundary(at + n.len())) {
                l.replace_range(at..at + n.len(), "<user>");
            }
        }
        let (head, path) = path_at(&l).map_or((l.as_str(), ""), |at| (&l[..at], "<path>"));
        let mut hidden = false;
        head.split_inclusive(char::is_whitespace).map(|w| {
            let bare = w.trim_end();
            if bare.is_empty() { w.to_string() } else { format!("{}{}", word(bare, &mut hidden, names), &w[bare.len()..]) }
        }).collect::<String>() + path
    };
    text.lines().map(line).collect::<Vec<_>>().join("\n")
}

fn source(at: &str) -> String {
    let parts: Vec<&str> = at.split(['/', '\\']).collect();
    let src = parts.iter().rposition(|p| *p == "src").unwrap_or(parts.len() - 1);
    let versioned = |p: &&str| p.rsplit_once('-').is_some_and(|(_, v)| v.starts_with(|c: char| c.is_ascii_digit()) && v.contains('.'));
    parts[src.saturating_sub((src > 0 && versioned(&parts[src - 1])) as usize)..].join("/")
}

fn stamped(line: &str) -> Option<(&str, &str)> {
    let shape = line.get(..19)?.bytes().enumerate().all(|(i, b)| match i {
        4 | 7 => b == b'-',
        10 => b == b' ',
        13 | 16 => b == b':',
        _ => b.is_ascii_digit(),
    });
    Some((&line[..19], line[19..].strip_prefix(' ')?)).filter(|_| shape)
}

fn frame(line: &str) -> Option<&str> {
    let (n, name) = line.trim().split_once(": ")?;
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || "_:<>$.{}&*,()#[] ".contains(c)) && (!name.contains(' ') || name.contains("::"));
    (n.parse::<u16>().is_ok() && name != "<unknown>" && plain).then_some(name)
}

fn said(rest: &str) -> String {
    if rest.starts_with("Chat ") {
        let why = rest.rsplit_once(" ended with an error: ").map_or("", |w| w.1);
        let status = why.split(|c: char| !c.is_ascii_digit()).find(|n| n.len() == 3 && n.starts_with(['4', '5'])).filter(|_| why.starts_with("API error"));
        let lower = why.to_lowercase();
        let why = REASONS.iter().find(|r| lower.starts_with(*r) || lower.starts_with(&format!("api error: {r}"))).map(|r| r.to_string()).or(status.map(|s| format!("API error {s}")));
        return format!("A chat ended with an error: {}", why.as_deref().unwrap_or(LEFT_OUT));
    }
    if rest.starts_with("Could not start ") && !rest.starts_with(PLAIN[0]) {
        let code = rest.rsplit_once("(os error ").and_then(|c| c.1.split(')').next()).filter(|c| c.parse::<i32>().is_ok());
        return format!("Could not start an agent{}", code.map_or(String::new(), |c| format!(" (os error {c})")));
    }
    match PLAIN.iter().find(|p| rest.starts_with(*p)) {
        Some(_) => rest.to_string(),
        None => LEFT_OUT.into(),
    }
}

fn panicked(rest: &str) -> String {
    let (head, why) = rest.split_once(": ").map_or((rest, ""), |(h, w)| (h, w));
    let at = head.split_once("' at ").map_or(String::new(), |a| format!(" at {}", source(a.1)));
    let known = ["called `Option::unwrap()` on a `None` value", "called `Result::unwrap()` on an `Err` value", "index out of bounds", "assertion failed", "attempt to ", "RefCell already ", "already borrowed", "already mutably borrowed"];
    match known.iter().find(|k| why.starts_with(*k)) {
        Some(k) if k.ends_with(' ') || k.starts_with("index") => format!("Panic{at}: {}", why.split(['`', '"', '\'']).next().unwrap_or_default().trim_end()),
        Some(k) => format!("Panic{at}: {k}"),
        None => format!("Panic{at}: {LEFT_OUT}"),
    }
}

pub fn log(text: &str) -> Vec<String> {
    let (mut lines, mut crash, mut open): (Vec<String>, Vec<String>, bool) = Default::default();
    for l in text.lines() {
        match stamped(l) {
            Some((when, rest)) if rest.starts_with("Panic on thread ") => (crash, open) = (vec![format!("{when} {}", panicked(rest))], true),
            Some((when, rest)) => {
                open = false;
                lines.push(format!("{when} {}", said(rest)));
            }
            None if open && crash.len() <= FRAMES => crash.extend(frame(l).map(|f| format!("  {f}"))),
            None => {}
        }
    }
    let skipped = lines.len().saturating_sub(LINES);
    lines.drain(..skipped);
    if !crash.is_empty() {
        lines.push("Last crash:".into());
        lines.extend(crash);
    }
    lines
}

pub fn read(files: Vec<PathBuf>) -> String {
    let tail = |p: &PathBuf| {
        let bytes = std::fs::read(p).ok()?;
        let from = bytes.len().saturating_sub(BYTES);
        Some(String::from_utf8_lossy(&bytes[from..]).into_owned())
    };
    files.iter().filter_map(tail).collect::<Vec<_>>().join("\n")
}

pub fn full(facts: &[String], settings: &[String], log: &[String]) -> String {
    let list = |l: &[String]| l.iter().map(|s| format!("- {s}\n")).collect::<String>();
    let log = if log.is_empty() { "Nothing logged".into() } else { log.join("\n") };
    format!("{}\n## Settings\n\n{}\n## Log\n\n```\n{log}\n```\n", list(facts), list(settings))
}

pub fn body(facts: &[String]) -> String {
    format!("{}\n## What happened\n\n\n\n## Details\n\nNova copied the settings and log to your clipboard: paste them here.\n", facts.iter().map(|s| format!("- {s}\n")).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hostile_line_loses_paths_names_emails_and_secrets() {
        let names = ["Joe".to_string(), "Ann Lee".into(), "JOES-PC".into()];
        for (from, to) in [
            (r"in C:\Users\Joe\My Secret Plan\x.rs: gone", "in <path>"),
            ("in c:/Users/joe/plan", "in <path>"),
            (r"at \\wsl.localhost\Ubuntu\home\ann\api", "at <path>"),
            ("(/home/ann/api broke)", "(<path>"),
            ("open ~/work/api now", "open <path>"),
            (r"open %APPDATA%\nova\x", "open <path>"),
            ("open $HOME/api", "open <path>"),
            ("see file:///home/ann/x", "see <path>"),
            ("mail joe.zhuo+x@example.com today", "mail <email> today"),
            ("ssh ann@10.0.0.4", "ssh <email>"),
            ("key sk-ant-api03-abc", "key <secret>"),
            ("Authorization: Bearer abc.def", "Authorization: Bearer <secret>"),
            ("url?token=abc", "<secret>"),
            ("password: hunter2 ok", "password: <secret> ok"),
            ("id 3f2a9c1d8e7b6a5f4d3c2b1a0f9e8d7c", "id <secret>"),
            ("JOE said joe's PC is joes-pc", "<user> said <user>'s PC is <user>"),
            ("Ann Lee's machine", "<user>'s machine"),
            ("read https://github.com/joezhuo2/nova/releases, v0.6.8", "read https://github.com/joezhuo2/nova/releases, v0.6.8"),
            ("né %é% ok é /é", "né %é% ok é <path>"),
            ("", ""),
        ] {
            assert_eq!(scrub(from, &names), to, "{from:?}");
        }
    }

    #[test]
    fn the_log_keeps_only_what_nova_wrote_itself() {
        let text = concat!(
            "2026-12-20 10:00:00 Chat 1d0b \"Fix the merger memo\" in C:\\Users\\Joe\\acme ended with an error: API error: rate limit reached for org Acme\n",
            "  stderr: reading acme/payroll.csv\n",
            "2026-12-20 10:01:00 Chat 2 \"T ended with an error: overloaded\" in /work/acme ended with an error: Exit code 1 salary = 90000\n",
            "2026-12-20 10:02:00 Chat 3 \"T\" in /work/acme ended with an error: API error: 529 acme\n",
            "2026-12-20 10:03:00 Could not start local:acme-box/model in /work/acme: No such file (os error 2)\n",
            "2026-12-20 10:04:00 A new kind of line about acme\n",
            "2026-12-20 10:05:00 Panic on thread 'main' at C:\\Users\\r\\.cargo\\registry\\src\\index-1\\cosmic-text-0.19.0\\src\\line.rs:185:30: byte index 3 is not a char boundary; it is inside 'é' of `acme memo`\n",
            "second acme line\n",
            "  1: acme plan\n",
            "   2: nova::ui::bar::Shell::build\n",
            "             at /home/ann/acme/src/ui/bar.rs:9\n",
            "   3: <unknown>\n",
            "2026-12-20 10:06:00 Update check failed: could not read https://github.com/joezhuo2/nova/releases/latest\n",
        );
        let kept = log(text);
        assert_eq!(kept[0], "2026-12-20 10:00:00 A chat ended with an error: rate limit");
        assert_eq!(kept[1], format!("2026-12-20 10:01:00 A chat ended with an error: {LEFT_OUT}"));
        assert_eq!(kept[2], "2026-12-20 10:02:00 A chat ended with an error: API error 529");
        assert_eq!(kept[3], "2026-12-20 10:03:00 Could not start an agent (os error 2)");
        assert!(kept[4].ends_with(LEFT_OUT) && kept[5].contains("Update check failed: could not read https://"), "{kept:?}");
        assert_eq!(kept[6..], ["Last crash:".to_string(), format!("2026-12-20 10:05:00 Panic at cosmic-text-0.19.0/src/line.rs:185:30: {LEFT_OUT}"), "  nova::ui::bar::Shell::build".into()]);
        let all = kept.join("\n").to_lowercase();
        assert!(["acme", "memo", "salary", "payroll", "users", "ann"].iter().all(|w| !all.contains(w)), "{all}");
    }

    #[test]
    fn a_panic_keeps_its_place_and_a_known_reason_without_the_text_it_quotes() {
        let at = "Panic on thread 'main' at src\\ui\\bar.rs:1:2: ";
        assert_eq!(panicked(&format!("{at}called `Result::unwrap()` on an `Err` value: \"acme\"")), "Panic at src/ui/bar.rs:1:2: called `Result::unwrap()` on an `Err` value");
        assert_eq!(panicked(&format!("{at}index out of bounds: the len is 3 but the index is 5")), "Panic at src/ui/bar.rs:1:2: index out of bounds: the len is 3 but the index is 5");
        assert_eq!(panicked(&format!("{at}acme")), format!("Panic at src/ui/bar.rs:1:2: {LEFT_OUT}"));
        let long: String = (0..60).map(|i| format!("2026-12-20 10:00:{:02} Update check failed\n", i % 60)).collect();
        assert_eq!(log(&long).len(), LINES);
    }
}
