use crate::agents::{Agent, Store, Window};
use crate::privacy;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

#[cfg_attr(any(test, unix), allow(dead_code))]
pub const APP_ID: &str = "joezhuo2.Nova";
pub const SCHEME: &str = "nova-toast";
const ID_MAX: usize = 100;

// demo runs print toasts instead of showing them
pub static OFF: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alert {
    Permission,
    Finished,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Permission,
    Question,
    Plan,
    Finished,
    Failed,
    Usage,
    Limit,
    Update,
    Running,
    Asked,
}

#[derive(Debug, PartialEq)]
pub enum Act {
    Show,
    Open(String),
    Install,
    Answer { chat: String, request: String, allow: bool },
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Answer(String),
    Gone,
    Ended,
}

#[derive(Debug, PartialEq)]
pub struct Toast {
    pub kind: Kind,
    pub tag: &'static str,
    pub group: String,
    pub lines: Vec<String>,
    pub launch: String,
    pub answer: Option<(String, String)>,
    pub install: bool,
}

fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= ID_MAX && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn uri(act: &Act) -> String {
    match act {
        Act::Show => format!("{SCHEME}:show"),
        Act::Open(chat) => format!("{SCHEME}:open/{chat}"),
        Act::Install => format!("{SCHEME}:install"),
        Act::Answer { chat, request, allow } => format!("{SCHEME}:{}/{chat}/{request}", if *allow { "allow" } else { "deny" }),
    }
}

pub fn parse(uri: &str) -> Option<Act> {
    let (scheme, rest) = uri.split_once(':')?;
    if !scheme.eq_ignore_ascii_case(SCHEME) || uri.len() > 3 * ID_MAX {
        return None;
    }
    let parts: Vec<&str> = rest.strip_suffix('/').unwrap_or(rest).split('/').collect();
    match parts[..] {
        ["show"] => Some(Act::Show),
        ["install"] => Some(Act::Install),
        ["open", chat] if id_ok(chat) => Some(Act::Open(chat.into())),
        [verb @ ("allow" | "deny"), chat, request] if id_ok(chat) && id_ok(request) => Some(Act::Answer { chat: chat.into(), request: request.into(), allow: verb == "allow" }),
        _ => None,
    }
}

// a request is answered only while the chat runs in this Nova and that exact request is still pending
pub fn verdict(store: &Store, running: bool, chat: &str, request: &str) -> Verdict {
    if !running {
        return Verdict::Ended;
    }
    let mine = |a: &&Agent| crate::root_of(store, &a.id) == chat;
    let asking = store.agents.iter().filter(mine).find(|a| a.pending_permission.as_ref().is_some_and(|p| p.request_id == request && answerable(p)));
    asking.map_or(Verdict::Gone, |a| Verdict::Answer(a.id.clone()))
}

fn answerable(p: &crate::agents::Permission) -> bool {
    id_ok(&p.request_id) && !crate::ui::ask::is_card(p)
}

pub fn escape(s: &str) -> String {
    s.chars().fold(String::with_capacity(s.len()), |mut out, c| {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
        out
    })
}

fn unlink(line: &str) -> String {
    let mut s = line.to_string();
    while let Some(mid) = s.find("](") {
        let (Some(open), Some(close)) = (s[..mid].rfind('['), s[mid..].find(')').map(|k| mid + k)) else { break };
        s = format!("{}{}{}", &s[..open], &s[open + 1..mid], &s[close + 1..]);
    }
    s
}

// the first `lines` lines of prose, without Markdown marks or control characters, at most `max` characters
pub fn clean(text: &str, lines: usize, max: usize) -> String {
    let mut fenced = false;
    let prose = text.lines().map(str::trim).filter(|l| {
        fenced ^= l.starts_with("```");
        !fenced && !l.starts_with("```") && !l.is_empty() && !l.starts_with('|')
    });
    let out: Vec<String> = prose
        .take(lines)
        .map(|l| {
            let l = l.trim_start_matches(['#', '>']).trim_start();
            let l = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")).unwrap_or(l);
            unlink(l).chars().filter(|c| !c.is_control() && !matches!(c, '*' | '`' | '~')).collect::<String>().trim().to_string()
        })
        .collect();
    crate::ui::inspect::short(&out.join(" "), max)
}

fn arg(input: &serde_json::Value) -> Option<&str> {
    ["command", "file_path", "notebook_path", "url", "query", "pattern", "prompt"].iter().find_map(|k| input[*k].as_str())
}

pub fn kind(alert: Alert, a: &Agent) -> Kind {
    match (alert, a.pending_permission.as_ref().map(|p| p.tool.as_str())) {
        (Alert::Finished, _) => Kind::Finished,
        (Alert::Failed, _) => Kind::Failed,
        (_, Some("AskUserQuestion" | "Elicitation")) => Kind::Question,
        (_, Some("ExitPlanMode")) => Kind::Plan,
        _ => Kind::Permission,
    }
}

pub fn for_agent(store: &Store, a: &Agent, kind: Alert, chat: &str, running: bool, now: u64) -> Toast {
    let title = store.get(chat).map(|c| clean(&c.title, 1, 60)).filter(|t| !t.is_empty()).unwrap_or_else(|| "Nova".into());
    let p = a.pending_permission.as_ref().filter(|_| kind == Alert::Permission);
    let (tag, what, detail) = match (kind, p) {
        (Alert::Permission, Some(p)) => {
            let first = |k: &str| p.input[k].as_str().or_else(|| p.input["questions"][0][k].as_str()).map(|t| clean(t, 1, 160));
            let (what, detail) = match p.tool.as_str() {
                "AskUserQuestion" => ("Has a question".to_string(), first("question")),
                "ExitPlanMode" => ("Has a plan ready for review".into(), first("plan")),
                "Elicitation" => ("Needs your input".into(), first("message").or_else(|| Some(clean(&p.description, 1, 160)))),
                tool => (format!("Needs permission for {}", clean(tool, 1, 60)), arg(&p.input).or(Some(p.description.as_str())).map(|t| clean(t, 1, 160))),
            };
            ("permission", what, detail)
        }
        (Alert::Permission, None) => ("permission", "Needs permission".into(), None),
        (Alert::Finished, _) => {
            let reply = a.messages.iter().rev().find(|m| !m.user && !m.thinking).map(|m| clean(&m.text, 2, 180)).filter(|r| !r.is_empty());
            let asked = a.messages.iter().rev().find(|m| m.user).map(|m| m.at).filter(|&at| at > 0 && at <= now);
            let took = asked.map_or("Finished".into(), |at| format!("Finished in {}", crate::ui::inspect::duration((now - at) * 1000)));
            ("finished", reply.unwrap_or_else(|| took.clone()), Some(took))
        }
        (Alert::Failed, _) => {
            let limited = a.limited_until.map(|_| "Reached a usage limit".to_string());
            let reason = a.error.clone().or_else(|| a.retry.as_ref().map(|r| r.3.clone())).map(|e| clean(&e, 2, 180)).or(limited);
            ("failed", "Stopped with an error".into(), reason.filter(|r| !r.is_empty()))
        }
    };
    let detail = detail.filter(|d| !d.is_empty() && *d != what);
    let answer = p.filter(|p| running && answerable(p) && id_ok(chat)).map(|p| (chat.to_string(), p.request_id.clone()));
    let launch = if id_ok(chat) { uri(&Act::Open(chat.into())) } else { uri(&Act::Show) };
    Toast { kind: self::kind(kind, a), tag, group: chat.into(), lines: [Some(title), Some(what), detail].into_iter().flatten().collect(), launch, answer, install: false }
}

pub fn note(kind: Kind, title: &str, text: &str) -> Toast {
    Toast { kind, tag: "note", group: "nova".into(), lines: vec![title.into(), text.into()], launch: uri(&Act::Show), answer: None, install: false }
}

pub const USAGE_STEPS: [u8; 3] = [60, 75, 90];
const NEW_WINDOW: u64 = 3600;

#[derive(Default)]
pub struct UsageWatch(HashMap<String, (u64, u8)>);

impl UsageWatch {
    pub fn new(store: &Store) -> Self {
        let mut w = Self::default();
        w.alerts(store, 0);
        w
    }

    pub fn alerts(&mut self, store: &Store, now: u64) -> Vec<Toast> {
        usage_windows(store).into_iter().filter_map(|(provider, label, w)| self.crossed(&format!("{provider}:{label}"), w).map(|pct| usage(&provider, &label, pct, w.resets_at, now))).collect()
    }

    pub fn crossed(&mut self, key: &str, w: Window) -> Option<u8> {
        let pct = (w.used * 100.0).round();
        let reached = USAGE_STEPS.into_iter().filter(|&s| pct >= f64::from(s)).last().unwrap_or(0);
        let Some((resets, level)) = self.0.get_mut(key) else {
            self.0.insert(key.into(), (w.resets_at, reached));
            return None;
        };
        if *resets != 0 && w.resets_at > *resets + NEW_WINDOW {
            *level = 0;
        }
        if w.resets_at != 0 {
            *resets = w.resets_at;
        }
        *level = (*level).min(reached);
        (reached > *level).then(|| {
            *level = reached;
            reached
        })
    }
}

pub fn usage_windows(store: &Store) -> Vec<(String, String, Window)> {
    let label = |key: &str| if key == "claude" { "Claude".into() } else { crate::agents::handoff::label(key) };
    let usages = store.usage.map(|u| ("claude", u)).into_iter().chain(store.usages.iter().filter_map(|(k, u)| Some((k.as_str(), (*u)?))));
    let claude = usages.flat_map(|(k, u)| [("5h", Some(u.five_hour)), ("7d", Some(u.seven_day)), ("Fable", u.fable)].map(|(l, w)| (label(k), l, w))).filter_map(|(n, l, w)| Some((n, l.to_string(), w?)));
    let others = store.limits.iter().flat_map(|(id, l)| l.iter().map(move |(name, w)| (label(id), name.clone(), *w)));
    claude.chain(others).collect()
}

pub fn usage(provider: &str, label: &str, pct: u8, resets_at: u64, now: u64) -> Toast {
    let window = match label {
        "5h" => "5-hour limit".to_string(),
        "7d" => "Weekly limit".into(),
        "Limit" => "Usage limit".into(),
        l => format!("{l} limit"),
    };
    let text = match resets_at.checked_sub(now).filter(|_| resets_at != 0) {
        Some(left) => format!("{window}, resets in {}", crate::ui::bar::remaining(left)),
        None => window,
    };
    Toast { kind: Kind::Usage, tag: "usage", group: format!("usage-{provider}-{label}").replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_"), lines: vec![format!("{provider} usage at {pct}%"), text], launch: uri(&Act::Show), answer: None, install: false }
}

// "22-7" or "22:30-07:00" as minutes of the day
pub fn hours(text: &str) -> Option<(u32, u32)> {
    let minute = |t: &str| {
        let (h, m) = t.trim().split_once(':').unwrap_or((t.trim(), "0"));
        let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    };
    let (from, to) = text.split_once(['-', '\u{2013}'])?;
    Some((minute(from)?, minute(to)?)).filter(|(from, to)| from != to)
}

pub fn within((from, to): (u32, u32), minute: u32) -> bool {
    if from < to { (from..to).contains(&minute) } else { minute >= from || minute < to }
}

// what was held while quiet, as one notification; a single one arrives as itself, buttons included
pub fn digest(mut held: Vec<Toast>) -> Toast {
    if held.len() == 1 {
        return held.remove(0);
    }
    let said: Vec<String> = held.iter().map(|t| faces(t).into_iter().take(2).collect::<Vec<_>>().join(": ")).collect();
    note(Kind::Asked, &format!("{} notifications while quiet", held.len()), &crate::ui::inspect::short(&said.join(" \u{B7} "), 240))
}

fn faces(t: &Toast) -> Vec<String> {
    let chat = matches!(t.tag, "permission" | "finished" | "failed") && t.lines.first().is_some_and(|l| l != "Nova");
    t.lines.iter().enumerate().map(|(i, l)| if i == 0 && chat { privacy::chat(&t.group, l) } else { privacy::shown(l) }.into_owned()).collect()
}

pub fn xml(t: &Toast, silent: bool) -> String {
    let texts: String = faces(t).iter().map(|l| format!("<text>{}</text>", escape(l))).collect();
    let button = |label: &str, allow: bool, (chat, request): &(String, String)| {
        let act = Act::Answer { chat: chat.clone(), request: request.clone(), allow };
        format!(r#"<action content="{label}" activationType="protocol" arguments="{}"/>"#, escape(&uri(&act)))
    };
    let actions = match &t.answer {
        Some(a) => format!("<actions>{}{}</actions>", button("Allow", true, a), button("Deny", false, a)),
        None if t.install => format!(r#"<actions><action content="Install now" activationType="protocol" arguments="{}"/></actions>"#, escape(&uri(&Act::Install))),
        None => String::new(),
    };
    let audio = if silent { r#"<audio silent="true"/>"# } else { "" };
    format!(r#"<toast launch="{}" activationType="protocol"><visual><binding template="ToastGeneric">{texts}</binding></visual>{actions}{audio}</toast>"#, escape(&t.launch))
}

#[cfg_attr(any(test, unix), allow(dead_code))]
enum Job {
    Register(bool),
    Show(String, &'static str, String),
    Remove(&'static str, String),
    Clear(String),
    Sweep,
}

#[cfg(not(test))]
fn post(job: Job) {
    static JOBS: std::sync::OnceLock<std::sync::mpsc::Sender<Job>> = std::sync::OnceLock::new();
    if OFF.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let jobs = JOBS.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || rx.into_iter().for_each(run));
        tx
    });
    _ = jobs.send(job);
}

#[cfg(test)]
fn post(_: Job) {}

pub fn show(t: &Toast, silent: bool) {
    #[cfg(windows)]
    post(Job::Show(xml(t, silent), t.tag, t.group.clone()));
    #[cfg(unix)]
    post(Job::Show(faces(t).join("\n"), if silent { "" } else { "sound" }, t.group.clone()));
}

pub fn remove(tag: &'static str, group: &str) {
    post(Job::Remove(tag, group.into()));
}

pub fn sweep() {
    post(Job::Sweep);
}

pub fn clear(group: &str) {
    post(Job::Clear(group.into()));
}

// `force` points an existing registration at this exe; without it only a missing one is written
pub fn register(force: bool) {
    post(Job::Register(force));
}

// no buttons, tags or history here: a notification only says what happened; the text goes as arguments, never through a shell
#[cfg(all(unix, not(test)))]
fn run(job: Job) {
    let Job::Show(text, sound, _) = job else { return };
    let (title, body) = text.split_once('\n').unwrap_or((&text, ""));
    // an argument that starts with a dash would read as an option
    let arg = |s: &str| if s.starts_with('-') { format!(" {s}") } else { s.to_string() };
    let mut cmd = if cfg!(target_os = "macos") {
        let show = if sound.is_empty() { "display notification (item 2 of argv) with title (item 1 of argv)" } else { "display notification (item 2 of argv) with title (item 1 of argv) sound name \"default\"" };
        let mut c = std::process::Command::new("osascript");
        c.args(["-e", "on run argv", "-e", show, "-e", "end run", &arg(title), &arg(body)]);
        c
    } else {
        let mut c = std::process::Command::new("notify-send");
        c.args(["--app-name", "Nova", "--", title, body]);
        c
    };
    if let Err(e) = cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status() {
        eprintln!("toast: {e}");
    }
}

#[cfg(all(windows, not(test)))]
fn run(job: Job) {
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    use windows::core::HSTRING;
    let id = HSTRING::from(APP_ID);
    let done = match job {
        Job::Register(force) => {
            registry::write(force);
            Ok(())
        }
        Job::Show(xml, tag, group) => (|| -> windows::core::Result<()> {
            let doc = XmlDocument::new()?;
            doc.LoadXml(&HSTRING::from(xml))?;
            let toast = ToastNotification::CreateToastNotification(&doc)?;
            toast.SetTag(&HSTRING::from(tag))?;
            toast.SetGroup(&HSTRING::from(group))?;
            ToastNotificationManager::CreateToastNotifierWithId(&id)?.Show(&toast)
        })(),
        Job::Remove(tag, group) => ToastNotificationManager::History().and_then(|h| h.RemoveGroupedTagWithId(&HSTRING::from(tag), &HSTRING::from(group), &id)),
        Job::Clear(group) => ToastNotificationManager::History().and_then(|h| h.RemoveGroupWithId(&HSTRING::from(group), &id)),
        Job::Sweep => ToastNotificationManager::History().and_then(|h| h.ClearWithId(&id)),
    };
    if let Err(e) = done {
        eprintln!("toast: {e}");
    }
}

#[cfg(all(windows, not(test)))]
mod registry {
    use super::{APP_ID, SCHEME};
    use crate::platform::wide;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::LibraryLoader::{FindResourceW, GetModuleHandleW, LoadResource, LockResource, SizeofResource};
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{LookupIconIdFromDirectoryEx, RT_GROUP_ICON, RT_ICON};

    fn read(key: &str, value: &str) -> Option<String> {
        let (key, value) = (wide(key), wide(value));
        let (mut text, mut bytes) = ([0u16; 1024], 2048u32);
        let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, null_mut(), text.as_mut_ptr() as _, &mut bytes) == 0 };
        found.then(|| String::from_utf16_lossy(&text[..(bytes as usize / 2).min(1024)]).trim_end_matches('\0').to_string())
    }

    fn set(key: &str, value: &str, data: &str) {
        let (key, value, data) = (wide(key), wide(value), wide(data));
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, data.as_ptr() as _, (data.len() * 2) as u32) };
    }

    // the 256 px PNG of the icon built into nova.exe, so the notification centre shows Nova's own icon
    fn icon() -> Option<&'static [u8]> {
        unsafe {
            let module = GetModuleHandleW(null());
            let group = FindResourceW(module, 1 as _, RT_GROUP_ICON);
            let dir = LockResource(LoadResource(module, group)) as *const u8;
            if group.is_null() || dir.is_null() {
                return None;
            }
            let entry = FindResourceW(module, LookupIconIdFromDirectoryEx(dir, 1, 256, 256, 0) as usize as _, RT_ICON);
            let data = LockResource(LoadResource(module, entry)) as *const u8;
            let bytes = (!entry.is_null() && !data.is_null()).then(|| std::slice::from_raw_parts(data, SizeofResource(module, entry) as usize))?;
            bytes.starts_with(b"\x89PNG").then_some(bytes)
        }
    }

    pub fn write(force: bool) {
        let Ok(exe) = std::env::current_exe() else { return };
        let command = format!("\"{}\" --toast \"%1\"", exe.display());
        let open = format!("Software\\Classes\\{SCHEME}\\shell\\open\\command");
        let now = read(&open, "");
        let png = std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join("nova").join("nova.png"));
        let stale = now.as_deref() == Some(command.as_str()) && png.as_ref().zip(icon()).is_some_and(|(p, new)| std::fs::read(p).is_ok_and(|old| old != new));
        if stale {
            _ = png.as_ref().zip(icon()).map(|(p, new)| std::fs::write(p, new));
        }
        if now.as_deref() == Some(command.as_str()) || (!force && now.is_some()) {
            return;
        }
        let app = format!("Software\\Classes\\AppUserModelId\\{APP_ID}");
        if let (Some(png), Some(bytes)) = (&png, icon()) {
            _ = png.parent().map(std::fs::create_dir_all);
            if std::fs::write(png, bytes).is_ok() {
                set(&app, "IconUri", &png.display().to_string());
            }
        }
        set(&app, "DisplayName", "Nova");
        set(&format!("Software\\Classes\\{SCHEME}"), "", "URL:Nova notification");
        set(&format!("Software\\Classes\\{SCHEME}"), "URL Protocol", "");
        set(&open, "", &command);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentEvent as E, Message, Permission, Source, Status};

    #[test]
    fn quiet_hours_read_plain_or_clock_times_and_wrap_past_midnight() {
        assert_eq!((hours("22-7"), hours(" 22:30 - 07:00 "), hours("9\u{2013}17")), (Some((1320, 420)), Some((1350, 420)), Some((540, 1020))));
        assert_eq!([hours(""), hours("22"), hours("24-7"), hours("22:60-7"), hours("7-7"), hours("a-b")], [None; 6]);
        let night = hours("22-7").unwrap();
        assert!(within(night, 1320) && within(night, 1439) && within(night, 0) && within(night, 419));
        assert!(!within(night, 420) && !within(night, 720) && !within(night, 1319));
        assert!(within((540, 1020), 540) && !within((540, 1020), 1020) && !within((540, 1020), 60));
    }

    #[test]
    fn held_notifications_arrive_as_one_and_a_single_one_as_itself() {
        let one = Toast { kind: Kind::Permission, tag: "permission", group: "c1".into(), lines: vec!["Fix CI".into(), "Needs permission for Bash".into(), "cargo test".into()], launch: uri(&Act::Open("c1".into())), answer: Some(("c1".into(), "r1".into())), install: false };
        let two = note(Kind::Asked, "Update found", "Nova v9 is ready.");
        let d = digest(vec![Toast { kind: one.kind, lines: one.lines.clone(), group: "c1".into(), launch: one.launch.clone(), answer: one.answer.clone(), tag: "permission", install: false }, two]);
        assert_eq!((d.tag, d.group.as_str(), d.launch.as_str(), &d.answer), ("note", "nova", "nova-toast:show", &None));
        assert_eq!(d.lines, ["2 notifications while quiet", "Fix CI: Needs permission for Bash \u{B7} Update found: Nova v9 is ready."]);
        assert_eq!(digest(vec![Toast { kind: one.kind, lines: one.lines.clone(), group: "c1".into(), launch: one.launch.clone(), answer: one.answer.clone(), tag: "permission", install: false }]), one);
    }

    fn chat(store: &mut Store, id: &str, title: &str) {
        store.apply(id, E::Init { source: Source::Spawned, folder: "C:\\w".into(), model: String::new(), mode: String::new() });
        store.apply(id, E::Title(title.into()));
    }

    fn ask(store: &mut Store, id: &str, request: &str, tool: &str, input: serde_json::Value) {
        let p = Permission { request_id: request.into(), tool: tool.into(), description: String::new(), input, tool_use: "t".into(), suggestions: Default::default() };
        store.apply(id, E::Permission(Some(p)));
    }

    #[test]
    fn activation_arguments_accept_only_known_actions_with_plain_ids() {
        assert_eq!(parse("nova-toast:show"), Some(Act::Show));
        assert_eq!(parse("NOVA-TOAST:open/abc-1_2/"), Some(Act::Open("abc-1_2".into())));
        assert_eq!(parse("nova-toast:deny/c/r"), Some(Act::Answer { chat: "c".into(), request: "r".into(), allow: false }));
        let act = Act::Answer { chat: "6f3c2a8e-4b1d".into(), request: "a9dbc826-2c85".into(), allow: true };
        assert_eq!(parse(&uri(&act)), Some(act), "what a toast carries parses back");
        assert_eq!(parse(&uri(&Act::Install)), Some(Act::Install));
        let update = Toast { install: true, ..note(Kind::Update, "Update ready", "Nova v9 installs when you are away or when you quit.") };
        assert!(xml(&update, true).contains(r#"<action content="Install now" activationType="protocol" arguments="nova-toast:install"/>"#));
        assert!(!xml(&note(Kind::Asked, "Update found", "Nova v9 is ready."), true).contains("<actions>"));
        let long = format!("nova-toast:open/{}", "a".repeat(101));
        for hostile in ["", "nova-toast:", "nova-toast:run/x", "other:open/x", "nova-toast:open/../x", "nova-toast:open/a b", "nova-toast:allow/c", "nova-toast:allow/c/r/x", "nova-toast:allow//r", "nova-toast:open/x%20y", "nova-toast:open/x\"&calc", "nova-toast:open/é", &long] {
            assert_eq!(parse(hostile), None, "{hostile}");
        }
    }

    #[test]
    fn allow_answers_only_the_exact_pending_request_of_that_chat() {
        let mut store = Store::default();
        chat(&mut store, "a", "First");
        chat(&mut store, "b", "Second");
        ask(&mut store, "a", "req-1", "Bash", serde_json::json!({"command": "ls"}));
        store.apply("a", E::Subagent { id: "sub".into(), title: "Helper".into(), model: None });
        ask(&mut store, "sub", "req-2", "Write", serde_json::json!({"file_path": "x"}));
        assert_eq!(verdict(&store, true, "a", "req-1"), Verdict::Answer("a".into()));
        assert_eq!(verdict(&store, true, "a", "req-2"), Verdict::Answer("sub".into()), "a subagent's request belongs to its chat");
        assert_eq!(verdict(&store, true, "b", "req-1"), Verdict::Gone, "another chat's request id does not answer it");
        assert_eq!(verdict(&store, true, "a", "req-9"), Verdict::Gone);
        assert_eq!(verdict(&store, false, "a", "req-1"), Verdict::Ended, "an agent that ended with Nova cannot be answered");
        store.apply("a", E::Permission(None));
        assert_eq!(verdict(&store, true, "a", "req-1"), Verdict::Gone, "an answered request is not answered twice");
        ask(&mut store, "b", "req-3", "AskUserQuestion", serde_json::json!({}));
        assert_eq!(verdict(&store, true, "b", "req-3"), Verdict::Gone, "a question needs its card, not Allow");
    }

    #[test]
    fn toast_text_says_what_happened_and_escapes_what_agents_wrote() {
        let mut store = Store::default();
        chat(&mut store, "a", "Fix <the> \"build\" & ship\u{7}");
        ask(&mut store, "a", "req-1", "Bash", serde_json::json!({"command": "rm -rf target && echo '<done>'\nsecond line"}));
        let a = store.get("a").unwrap();
        let t = for_agent(&store, a, Alert::Permission, "a", true, 0);
        assert_eq!(t.lines, ["Fix <the> \"build\" & ship", "Needs permission for Bash", "rm -rf target && echo '<done>'"]);
        let x = xml(&t, true);
        assert!(x.contains("<text>Fix &lt;the&gt; &quot;build&quot; &amp; ship</text>") && x.contains("echo &apos;&lt;done&gt;&apos;"), "{x}");
        assert!(x.contains(r#"arguments="nova-toast:allow/a/req-1""#) && x.contains(r#"arguments="nova-toast:deny/a/req-1""#) && x.contains(r#"<audio silent="true"/>"#));
        assert!(x.contains(r#"launch="nova-toast:open/a""#) && !x.contains('\u{7}'));
        assert!(for_agent(&store, a, Alert::Permission, "a", false, 0).answer.is_none(), "no buttons for a chat this Nova does not run");

        store.apply("a", E::Text(Message { user: true, text: "go".into(), at: 1000, ..Default::default() }));
        store.apply("a", E::Text(Message { user: false, text: "## Done\n\nThe **build** passes, see [the log](https://x.y/log).\n```\ncode\n```\nThird line".into(), ..Default::default() }));
        store.apply("a", E::Status(Status::Waiting));
        let t = for_agent(&store, store.get("a").unwrap(), Alert::Finished, "a", true, 1125);
        assert_eq!(t.lines[1..], ["Done The build passes, see the log.", "Finished in 2m05s"]);
        assert_eq!((t.tag, t.answer.as_ref()), ("finished", None));

        store.apply("a", E::Failed(format!("API error: {}", "x".repeat(400))));
        let t = for_agent(&store, store.get("a").unwrap(), Alert::Failed, "a", true, 0);
        assert_eq!(t.lines[1], "Stopped with an error");
        assert!(t.lines[2].starts_with("API error: xxx") && t.lines[2].chars().count() == 180 && t.lines[2].ends_with('…'));
    }

    #[test]
    fn usage_alerts_fire_once_per_step_and_rearm_when_the_window_resets() {
        let mut w = UsageWatch::default();
        let at = |used: f64, resets_at: u64| Window { used, resets_at };
        assert_eq!(w.crossed("c:5h", at(0.7, 18_000)), None, "the first reading is where Nova starts from");
        assert_eq!(w.crossed("c:5h", at(0.74, 18_000)), None);
        assert_eq!(w.crossed("c:5h", at(0.749, 18_010)), Some(75), "75% as shown, and a small move of the reset time keeps the window");
        assert_eq!(w.crossed("c:5h", at(0.8, 18_000)), None, "once per step");
        assert_eq!(w.crossed("c:5h", at(0.97, 18_000)), Some(90));
        assert_eq!(w.crossed("c:5h", at(1.0, 18_000)), None);
        assert_eq!(w.crossed("c:5h", at(0.95, 36_000)), Some(90), "a new window arms every step again");
        assert_eq!(w.crossed("c:5h", at(0.02, 36_000)), None);
        assert_eq!(w.crossed("c:5h", at(0.61, 36_000)), Some(60), "usage that fell back under a step arms it again");
        assert_eq!(w.crossed("c:7d", at(0.95, 0)), None, "each window keeps its own steps");
        assert_eq!(w.crossed("c:7d", at(0.2, 0)), None);
        assert_eq!(w.crossed("c:7d", at(0.92, 0)), Some(90), "jumping past several steps says the highest once");
        assert_eq!(w.crossed("c:7d", at(0.99, 0)), None);
    }

    #[test]
    fn usage_alerts_cover_every_window_and_say_where_and_when_it_resets() {
        let mut store = Store { usage: Some(crate::agents::Usage { five_hour: Window { used: 0.1, resets_at: 9_000 }, seven_day: Window { used: 0.1, resets_at: 0 }, fable: None, credits: None }), ..Store::default() };
        store.limits.insert("codex".into(), vec![("7d".into(), Window { used: 0.5, resets_at: 0 })]);
        let mut w = UsageWatch::new(&store);
        assert!(w.alerts(&store, 0).is_empty());
        let u = store.usage.as_mut().unwrap();
        (u.five_hour.used, u.fable) = (0.62, Some(Window { used: 0.1, resets_at: 0 }));
        store.limits.insert("codex".into(), vec![("7d".into(), Window { used: 0.76, resets_at: 0 }), ("Limit".into(), Window { used: 0.9, resets_at: 0 })]);
        store.limits.insert("kiro".into(), vec![("Credits".into(), Window { used: 0.91, resets_at: 0 })]);
        let said: Vec<Vec<String>> = w.alerts(&store, 1_800).into_iter().map(|t| t.lines).collect();
        assert_eq!(said, [vec!["Claude usage at 60%", "5-hour limit, resets in 2h00m"], vec!["Codex usage at 75%", "Weekly limit"]]);
        store.usage.as_mut().unwrap().fable = Some(Window { used: 0.6, resets_at: 0 });
        let t = w.alerts(&store, 0).remove(0);
        assert_eq!((t.tag, t.group.as_str(), t.lines[1].as_str()), ("usage", "usage-Claude-Fable", "Fable limit"));
        assert_eq!(usage("Kiro", "Credits", 90, 100, 200).lines, ["Kiro usage at 90%", "Credits limit"]);
    }

    #[test]
    fn a_title_of_any_shape_is_masked_in_a_notification_and_in_the_digest() {
        privacy::set(privacy::ALWAYS, None);
        for title in ["Project 5 layoffs", "Chat 2 with Dr Smith", "2027", "\u{1F389}", "qqword", "Auto", "192.168.4.20"] {
            let one = || Toast { kind: Kind::Finished, tag: "finished", group: "c1".into(), lines: vec![title.into(), "Done".into()], launch: uri(&Act::Show), answer: None, install: false };
            assert_eq!(faces(&one()), ["Chat\u{A0}1", "Done"]);
            assert!(!xml(&one(), false).contains(title) && !digest(vec![one(), one()]).lines.iter().any(|l| l.contains(title)), "{title}");
        }
        privacy::set("off", None);
    }

    #[test]
    fn a_question_toast_shows_the_question() {
        let mut store = Store::default();
        chat(&mut store, "a", "");
        ask(&mut store, "a", "req-1", "AskUserQuestion", serde_json::json!({"questions": [{"question": "Which **database**?", "options": []}]}));
        let t = for_agent(&store, store.get("a").unwrap(), Alert::Permission, "a", true, 0);
        assert_eq!(t.lines, ["Nova", "Has a question", "Which database?"]);
        assert!(t.answer.is_none());
    }
}
