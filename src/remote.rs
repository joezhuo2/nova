use crate::agents::{Agent, AgentEvent, Source, Status, Store};
use crate::setup::{self, Hub, Job};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, RwLock, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const INSTALL: &str = "curl -fsSL https://claude.ai/install.sh | bash";
const SHELL: &str = "exec \"${SHELL:-sh}\" -l";
const SESSIONS: &str = r#"cd ~/.claude/projects 2>/dev/null || exit 0
ls -t -- */*.jsonl 2>/dev/null | grep -v '/agent-' | head -n 12 | while IFS= read -r f; do
  printf '@@nova %s %s\n' "$f" "$(stat -c %Y -- "$f" 2>/dev/null || stat -f %m -- "$f")"
  head -n 60 -- "$f" | head -c 150000; echo
done"#;
const META: &str = r#"if [ -f "$1" ]; then stat -c '%s %Y' -- "$1" 2>/dev/null || stat -f '%z %m' -- "$1"; elif [ -e "$1" ]; then echo other; else echo missing; fi"#;
const SAVE: &str = r#"t="$1.nova-save.$$"
cat > "$t" && n=$(wc -c < "$t") && { [ $n -eq "$2" ] || { echo 'the file did not arrive whole, so it was left as it was' >&2; false; }; } && cat -- "$t" > "$1"
s=$?; rm -f -- "$t"; exit $s"#;
const PARENT: &str = r#"for f in ~/.claude/projects/*/"$1".jsonl; do [ -f "$f" ] && exec grep -F -- "$2" "$f"; done; exit 3"#;
const TURN: &str = r#"for f in ~/.claude/projects/*/"$1".jsonl; do [ -f "$f" ] && exec awk -v t="$2" '!s && index($0, t) && index($0, "file-history-snapshot") { s = 1 } s { print } s && !index($0, t) && index($0, "\"file-history-snapshot\"") && index($0, "\"isSnapshotUpdate\":false") { exit }' "$f"; done; exit 3"#;
const FILES: &str = r#"while IFS= read -r f; do
  case $f in '~/'*) f="$HOME/${f#'~/'}";; esac
  if [ -f "$f" ] && n=$(wc -c < "$f"); then n=$((n)); printf '%s %s\n' "$n" "$(stat -c %Y -- "$f" 2>/dev/null || stat -f %m -- "$f")"; head -c "$n" < "$f"; else echo '- 0'; fi
done"#;
const PARENTS: &str = r#"mkdir -p -- "$(dirname -- "$1")""#;
const TRASH: &str = r#"d="${XDG_DATA_HOME:-$HOME/.local/share}/Trash"; n="$(basename -- "$1").nova-$$"
mkdir -p -- "$d/files" "$d/info" && printf '[Trash Info]\nPath=%s\nDeletionDate=%s\n' "$1" "$(date +%Y-%m-%dT%H:%M:%S)" > "$d/info/$n.trashinfo" && mv -- "$1" "$d/files/$n""#;
const FOLDER: &str = r#"unset CDPATH; case $1 in '~') cd;; '~/'*) cd -- "$HOME/${1#'~/'}";; *) cd -- "$1";; esac && pwd"#;
const REFUSED: &str = "Permission denied (";

#[derive(Clone, Debug, PartialEq)]
pub enum Remote {
    Ssh { target: String, port: Option<u16> },
    Wsl { distro: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Host {
    pub name: String,
    pub remote: Remote,
    pub folder: String,
    pub password: bool,
}

static HOSTS: RwLock<Vec<Host>> = RwLock::new(Vec::new());

pub fn set_hosts(hosts: &[Host]) {
    *HOSTS.write().unwrap_or_else(|e| e.into_inner()) = hosts.to_vec();
}

fn host_of(r: &Remote) -> Option<Host> {
    HOSTS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.remote == *r).cloned()
}

pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

pub fn valid_target(t: &str) -> bool {
    let chars = t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'));
    chars && t.len() <= 200 && t.split('@').count() <= 2 && t.split('@').all(|p| !p.is_empty() && !p.starts_with('-'))
}

pub fn valid_distro(d: &str) -> bool {
    !d.is_empty() && d.len() <= 64 && !d.starts_with('-') && d.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub fn valid_folder(f: &str) -> bool {
    (f.starts_with('/') || f == "~" || f.starts_with("~/")) && f.len() <= 4096 && !f.chars().any(char::is_control)
}

impl Remote {
    fn prefix(&self) -> String {
        match self {
            Remote::Ssh { target, port: Some(p) } => format!("ssh://{target}:{p}"),
            Remote::Ssh { target, port: None } => format!("ssh://{target}"),
            Remote::Wsl { distro } => format!("wsl://{distro}"),
        }
    }

    pub fn path(&self, folder: &str) -> PathBuf {
        PathBuf::from(format!("{}{}{folder}", self.prefix(), if folder.starts_with('~') { "/" } else { "" }))
    }

    pub fn shown(&self) -> String {
        match self {
            Remote::Ssh { target, port } if crate::privacy::on() => format!("SSH {}{}", crate::privacy::server(target), port.map_or(String::new(), |p| format!(":{p}"))),
            Remote::Wsl { distro } if crate::privacy::on() => format!("WSL {}", crate::privacy::server(distro)),
            _ => self.label(),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Remote::Ssh { target, port: Some(p) } => format!("SSH {target} port {p}"),
            Remote::Ssh { target, port: None } => format!("SSH {target}"),
            Remote::Wsl { distro } => format!("WSL {distro}"),
        }
    }

    pub fn target(&self) -> &str {
        match self {
            Remote::Ssh { target, .. } => target,
            Remote::Wsl { distro } => distro,
        }
    }
}

pub fn split(path: &Path) -> Option<(Remote, String)> {
    let s = path.to_str()?.replace('\\', "/");
    let (kind, rest) = s.split_once("://")?;
    let (host, folder) = rest.find('/').map_or((rest, "/"), |i| (&rest[..i], &rest[i..]));
    let folder = folder.strip_prefix('/').filter(|f| f.starts_with('~')).unwrap_or(folder);
    let remote = match kind {
        "ssh" => {
            let (target, port) = match host.rsplit_once(':') {
                Some((t, p)) => (t, Some(p.parse().ok().filter(|&p| p > 0)?)),
                None => (host, None),
            };
            valid_target(target).then(|| Remote::Ssh { target: target.into(), port })?
        }
        "wsl" => valid_distro(host).then(|| Remote::Wsl { distro: host.into() })?,
        _ => return None,
    };
    valid_folder(folder).then(|| (remote, folder.to_string()))
}

pub fn host(path: &Path) -> Option<Host> {
    let (r, _) = split(path)?;
    Some(host_of(&r).unwrap_or_else(|| Host { name: r.target().to_string(), remote: r, folder: "~".into(), password: false }))
}

pub fn name(path: &Path) -> Option<String> {
    host(path).map(|h| h.name)
}

pub fn locate(folder: &Path, file: &str) -> Option<PathBuf> {
    let (r, base) = split(folder)?;
    let file = file.replace('\\', "/");
    Some(r.path(&if file.starts_with('/') { file } else { format!("{}/{file}", base.trim_end_matches('/')) }))
}

// A session the desktop app ran over SSH keeps its remote cwd; give it the remote whose default folder holds it, or the only SSH remote.
pub fn adopt(folder: &Path, hosts: &[Host]) -> Option<PathBuf> {
    let cwd = folder.to_str().filter(|f| f.starts_with('/') && valid_folder(f))?;
    let ssh: Vec<&Host> = hosts.iter().filter(|h| matches!(h.remote, Remote::Ssh { .. })).collect();
    let holds = |h: &&&Host| h.folder.starts_with('/') && (cwd == h.folder || cwd.starts_with(&format!("{}/", h.folder.trim_end_matches('/'))));
    let best = ssh.iter().filter(holds).max_by_key(|h| h.folder.len()).or(if ssh.len() == 1 { ssh.first() } else { None })?;
    Some(best.remote.path(cwd))
}

pub fn local(path: &Path) -> Option<PathBuf> {
    match split(path) {
        None => Some(path.to_path_buf()),
        Some((Remote::Wsl { distro }, f)) if f.starts_with('/') => Some(PathBuf::from(format!(r"\\wsl.localhost\{distro}{}", f.replace('/', "\\")))),
        Some(_) => None,
    }
}

pub fn distro_of(path: &Path) -> Option<String> {
    let s = path.to_str()?.replace('/', "\\");
    let low = s.to_ascii_lowercase();
    let at = [r"\\wsl.localhost\", r"\\wsl$\"].iter().find(|p| low.starts_with(**p))?.len();
    s[at..].split('\\').next().filter(|d| valid_distro(d)).map(str::to_string)
}

pub fn wake(distro: &str, starting: impl FnOnce()) {
    let run = |args: &[&str]| {
        let mut cmd = Command::new("wsl.exe");
        cmd.args(args).stdin(Stdio::null());
        hidden(&mut cmd);
        cmd.output()
    };
    if !run(&["-l", "--running", "-q"]).is_ok_and(|o| distros(&o.stdout).iter().any(|d| d.eq_ignore_ascii_case(distro))) {
        starting();
        _ = run(&["-d", distro, "--exec", "true"]);
    }
}

// a file on this PC as the agent's machine sees it: WSL mounts the Windows drives, an SSH machine cannot reach them
pub fn seen(folder: &Path, file: &Path) -> Option<PathBuf> {
    match split(folder) {
        None => Some(file.to_path_buf()),
        Some((Remote::Wsl { .. }, _)) => {
            let s = file.to_str()?;
            let drive = s.chars().next().filter(|c| c.is_ascii_alphabetic() && s[1..].starts_with(":\\"))?;
            Some(PathBuf::from(format!("/mnt/{}/{}", drive.to_ascii_lowercase(), s[3..].replace('\\', "/"))))
        }
        Some(_) => None,
    }
}

// an extra folder goes only to a claude on its own machine, and Claude in Chrome talks to this PC's browser, so it never goes to a remote one
pub fn trim_args(folder: &Path, args: &[String]) -> Vec<String> {
    let here = split(folder).map(|s| s.0);
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--add-dir" => match (it.next(), &here) {
                (Some(d), None) if split(Path::new(d)).is_none() => out.extend([a.clone(), d.clone()]),
                (Some(d), Some(h)) => out.extend(split(Path::new(d)).filter(|s| s.0 == *h).map(|s| [a.clone(), s.1]).into_iter().flatten()),
                _ => {}
            },
            "--chrome" if here.is_some() => out.push("--no-chrome".into()),
            "--worktree" if here.is_some() => {}
            _ => out.push(a.clone()),
        }
    }
    out
}

fn script(folder: Option<&str>, argv: Option<&[&str]>, env: &[(String, String)]) -> String {
    let cd = match folder {
        Some("~") | None => String::new(),
        Some(f) if f.starts_with("~/") => format!("cd ~/{} && ", quote(&f[2..])),
        Some(f) => format!("cd {} && ", quote(f)),
    };
    let named = |k: &str| !k.is_empty() && k.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    let vars: String = env.iter().filter(|(k, _)| k.starts_with("CLAUDE_CODE_") && named(k)).map(|(k, v)| format!("export {k}={}; ", quote(v))).collect();
    let run = argv.map_or(SHELL.to_string(), |a| format!("exec {}", a.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")));
    format!("PATH=\"$HOME/.local/bin:$PATH\"; {vars}{cd}{run}")
}

fn ssh_args(target: &str, port: Option<u16>, password: bool, tty: bool, line: &str) -> Vec<String> {
    let mut a: Vec<String> = vec![if tty { "-t" } else { "-T" }.into()];
    if let Some(p) = port {
        a.extend(["-p".into(), p.to_string()]);
    }
    let auth: &[&str] = if password { &["NumberOfPasswordPrompts=1"] } else { &["PasswordAuthentication=no", "KbdInteractiveAuthentication=no"] };
    for o in ["ConnectTimeout=15", "ServerAliveInterval=15", "ServerAliveCountMax=3"].iter().chain(auth) {
        a.extend(["-o".into(), o.to_string()]);
    }
    a.extend(["--".into(), target.into(), line.into()]);
    a
}

fn askpass_env(target: &str) -> Vec<(String, String)> {
    let (Some((port, token)), Ok(exe)) = (server(), std::env::current_exe()) else { return Vec::new() };
    vec![("SSH_ASKPASS".into(), exe.to_string_lossy().into_owned()), ("SSH_ASKPASS_REQUIRE".into(), "force".into()), ("NOVA_ASKPASS".into(), format!("{port} {token} {target}"))]
}

pub fn hidden(cmd: &mut Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(cmd, 0x0800_0000);
    #[cfg(unix)]
    let _ = cmd;
}

fn build(ssh: &str, host: &Host, folder: Option<&str>, argv: Option<&[&str]>, env: &[(String, String)]) -> Command {
    let line = script(folder, argv, env);
    let mut cmd = match &host.remote {
        Remote::Ssh { target, port } => {
            let mut c = Command::new(ssh);
            c.args(ssh_args(target, *port, host.password, false, &format!("sh -lc {}", quote(&line)))).envs(askpass_env(target));
            c
        }
        Remote::Wsl { distro } => {
            let mut c = Command::new("wsl.exe");
            c.args(["-d", distro, "--exec", "sh", "-lc", &line]);
            c
        }
    };
    hidden(&mut cmd);
    cmd
}

pub fn quiet(host: &Host, argv: &[&str]) -> Command {
    let Remote::Ssh { target, port } = &host.remote else { return build("ssh", host, None, Some(argv), &[]) };
    if host.password && has_password(target) {
        return build("ssh", host, None, Some(argv), &[]);
    }
    let mut cmd = Command::new("ssh");
    cmd.args(["-o", "BatchMode=yes"]).args(ssh_args(target, *port, false, false, &format!("sh -lc {}", quote(&script(None, Some(argv), &[])))));
    cmd
}

pub fn command(folder: &Path, argv: &[&str], env: &[(String, String)]) -> Command {
    match (host(folder), split(folder)) {
        (Some(h), Some((_, f))) => build("ssh", &h, Some(&f), Some(argv), env),
        _ => {
            let mut cmd = Command::new(argv[0]);
            cmd.args(&argv[1..]).envs(env.iter().map(|(k, v)| (k, v)));
            if !folder.as_os_str().is_empty() {
                cmd.current_dir(folder);
            }
            hidden(&mut cmd);
            cmd
        }
    }
}

pub fn win_quote(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '"']) {
        return a.into();
    }
    let (mut out, mut slashes) = (String::from('"'), 0);
    for c in a.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => (out, slashes) = (out + &"\\".repeat(slashes * 2 + 1) + "\"", 0),
            c => (out, slashes) = (out + &"\\".repeat(slashes) + &c.to_string(), 0),
        }
    }
    out + &"\\".repeat(slashes * 2) + "\""
}

fn console_line(ssh: &str, host: &Host, folder: Option<&str>, argv: Option<&[&str]>) -> (String, Vec<(String, String)>) {
    let line = script(folder, argv, &[]);
    let (words, env) = match &host.remote {
        Remote::Ssh { target, port } => (std::iter::once(ssh.to_string()).chain(ssh_args(target, *port, host.password, true, &format!("sh -lc {}", quote(&line)))).collect::<Vec<_>>(), askpass_env(target)),
        Remote::Wsl { distro } => (["wsl.exe", "-d", distro, "--exec", "sh", "-lc", &line].map(String::from).to_vec(), Vec::new()),
    };
    (words.iter().map(|w| if cfg!(windows) { win_quote(w) } else { quote(w) }).collect::<Vec<_>>().join(" "), env)
}

pub fn shell_line(folder: &Path, argv: Option<&[&str]>) -> Option<(String, Vec<(String, String)>)> {
    let (h, (_, f)) = (host(folder)?, split(folder)?);
    Some(console_line("ssh", &h, Some(&f), argv))
}

pub fn refused(folder: &Path, said: &str) {
    if let Some((Remote::Ssh { target, .. }, _)) = split(folder).filter(|_| said.contains(REFUSED)) {
        forget(&target);
    }
}

pub fn watch_refusal(env: &[(String, String)]) -> Option<impl FnMut(&[u8]) + Send + 'static> {
    let target = env.iter().find(|(k, _)| k == "NOVA_ASKPASS")?.1.splitn(3, ' ').nth(2)?.to_string();
    let mut seen = Vec::new();
    Some(move |bytes: &[u8]| {
        seen = [&seen[seen.len().saturating_sub(REFUSED.len())..], bytes].concat();
        if String::from_utf8_lossy(&seen).contains(REFUSED) {
            forget(&target);
            seen.clear();
        }
    })
}

fn denied(folder: &Path, out: &Output) {
    if !out.status.success() {
        refused(folder, &String::from_utf8_lossy(&out.stderr));
    }
}

pub fn output(folder: &Path, argv: &[&str], input: Option<&[u8]>) -> io::Result<Output> {
    let mut cmd = command(folder, argv, &[]);
    let out = match input {
        None => cmd.stdin(Stdio::null()).output()?,
        Some(bytes) => {
            let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
            let mut stdin = child.stdin.take().expect("piped stdin");
            let bytes = bytes.to_vec();
            let writer = std::thread::spawn(move || stdin.write_all(&bytes));
            let out = child.wait_with_output()?;
            writer.join().map_err(|_| io::Error::other("the write stopped"))??;
            out
        }
    };
    denied(folder, &out);
    Ok(out)
}

fn failed(out: &Output) -> io::Error {
    let said = String::from_utf8_lossy(&out.stderr);
    io::Error::other(said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("the remote command failed").trim().to_string())
}

#[derive(Debug, PartialEq)]
pub enum Meta {
    Missing,
    Other,
    File(u64, Option<SystemTime>),
}

pub fn meta(path: &Path) -> io::Result<Meta> {
    let Some(at) = local(path) else {
        let out = output(path, &["sh", "-c", META, "sh", &split(path).map(|s| s.1).unwrap_or_default()], None)?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut words = text.split_whitespace();
        return match (out.status.success(), words.next(), words.next()) {
            (true, Some("missing"), _) => Ok(Meta::Missing),
            (true, Some("other"), _) => Ok(Meta::Other),
            (true, Some(len), Some(secs)) => Ok(Meta::File(len.parse().map_err(io::Error::other)?, secs.parse().ok().map(|s| UNIX_EPOCH + Duration::from_secs(s)))),
            _ => Err(failed(&out)),
        };
    };
    match std::fs::metadata(at) {
        Ok(m) if m.is_file() => Ok(Meta::File(m.len(), m.modified().ok())),
        Ok(_) => Ok(Meta::Other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Meta::Missing),
        Err(e) => Err(e),
    }
}

pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    let Some(at) = local(path) else {
        let out = output(path, &["cat", "--", &split(path).map(|s| s.1).unwrap_or_default()], None)?;
        return if out.status.success() { Ok(out.stdout) } else { Err(failed(&out)) };
    };
    std::fs::read(at)
}

pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let Some(at) = local(path) else {
        let out = output(path, &["sh", "-c", SAVE, "sh", &split(path).map(|s| s.1).unwrap_or_default(), &bytes.len().to_string()], Some(bytes))?;
        return if out.status.success() { Ok(()) } else { Err(failed(&out)) };
    };
    std::fs::write(at, bytes)
}

pub fn parent(folder: &Path, session: &str, at: &str) -> io::Result<Option<String>> {
    let home = split(folder).map_or_else(PathBuf::new, |(r, _)| r.path("~"));
    let out = output(&home, &["sh", "-c", PARENT, "sh", session, at], None)?;
    match out.status.code() {
        Some(0 | 1) => Ok(crate::agents::export::parent_in(&String::from_utf8_lossy(&out.stdout), at)),
        Some(3) => Err(io::Error::other("This session has no transcript to rewind")),
        _ => Err(failed(&out)),
    }
}

pub fn turn(folder: &Path, session: &str, at: &str) -> io::Result<String> {
    let out = output(folder, &["sh", "-c", TURN, "sh", session, at], None)?;
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).into_owned()) } else { Err(failed(&out)) }
}

type Files = HashMap<PathBuf, (Vec<u8>, u64)>;

fn parse_files(paths: &[PathBuf], mut raw: &[u8]) -> Option<Files> {
    let mut files = Files::new();
    for p in paths {
        let end = raw.iter().position(|b| *b == b'\n')?;
        let (len, stamp) = std::str::from_utf8(&raw[..end]).ok()?.split_once(' ')?;
        raw = &raw[end + 1..];
        if len != "-" {
            let (body, rest) = raw.split_at_checked(len.parse().ok()?)?;
            files.insert(p.clone(), (body.to_vec(), stamp.trim().parse().unwrap_or(0)));
            raw = rest;
        }
    }
    raw.is_empty().then_some(files)
}

pub fn files(paths: &[PathBuf]) -> io::Result<Files> {
    let Some((r, _)) = paths.first().and_then(|p| split(p)) else { return Ok(Files::new()) };
    let list: String = paths.iter().filter_map(|p| split(p)).map(|s| s.1 + "\n").collect();
    let out = output(&r.path("~"), &["sh", "-c", FILES], Some(list.as_bytes()))?;
    if !out.status.success() {
        return Err(failed(&out));
    }
    parse_files(paths, &out.stdout).ok_or_else(|| io::Error::other("the files changed while they were read"))
}

fn on_file(script: &str, path: &Path) -> io::Result<()> {
    let (r, f) = split(path).ok_or_else(|| io::Error::other("not a remote file"))?;
    let out = output(&r.path("~"), &["sh", "-c", script, "sh", &f], None)?;
    if out.status.success() { Ok(()) } else { Err(failed(&out)) }
}

pub fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    on_file(PARENTS, path)?;
    write(path, bytes)
}

pub fn trash(path: &Path) -> io::Result<()> {
    on_file(TRASH, path)
}

pub fn folder(chat: &Path, wanted: &str) -> Result<PathBuf, String> {
    let (Some(h), Some((r, _))) = (host(chat), split(chat)) else { return Err("This chat runs on this computer".into()) };
    let out = output(chat, &["sh", "-c", FOLDER, "sh", wanted], None).map_err(|e| format!("Could not reach {}: {e}", h.name))?;
    if out.status.code() == Some(255) {
        return Err(format!("Could not reach {}: {}", h.name, failed(&out)));
    }
    let said = String::from_utf8_lossy(&out.stdout);
    let at = said.lines().last().unwrap_or_default();
    match split(&r.path(at)) {
        _ if !out.status.success() => Err(format!("{wanted} is not a folder on {}", h.name)),
        Some((_, f)) if f == at && at.starts_with('/') => Ok(r.path(at)),
        _ => Err(format!("Nova cannot use {wanted} on {}: its path has characters Nova does not send", h.name)),
    }
}

struct Ask {
    id: u64,
    target: String,
    prompt: String,
    secret: bool,
    wait: Vec<mpsc::Sender<Option<String>>>,
}

#[derive(Default)]
struct Asks {
    list: Vec<Ask>,
    // the only place a password is kept: in this process's memory, until a login with it is refused or Nova exits
    saved: HashMap<(String, String), String>,
    refused: HashSet<String>,
    declined: HashSet<String>,
    next: u64,
}

static ASKS: LazyLock<Mutex<Asks>> = LazyLock::new(Mutex::default);
// tests that put a question up hold this, since the card shows only the first one
#[cfg(test)]
pub static ASKING: Mutex<()> = Mutex::new(());
static SERVER: OnceLock<Option<(u16, String)>> = OnceLock::new();

fn asks() -> MutexGuard<'static, Asks> {
    ASKS.lock().unwrap_or_else(|e| e.into_inner())
}

fn server() -> Option<(u16, String)> {
    if cfg!(test) {
        return None;
    }
    SERVER
        .get_or_init(|| {
            let listener = TcpListener::bind("127.0.0.1:0").ok()?;
            let port = listener.local_addr().ok()?.port();
            let token = format!("{}{}", crate::agents::driver::uuid(), crate::agents::driver::uuid()).replace('-', "");
            let key = token.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let key = key.clone();
                    std::thread::spawn(move || serve(stream, &key));
                }
            });
            Some((port, token))
        })
        .clone()
}

fn serve(stream: TcpStream, token: &str) {
    _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    if BufReader::new(&stream).take(64 * 1024).read_line(&mut line).is_err() {
        return;
    }
    let Ok(v) = serde_json::from_str::<Value>(&line) else { return };
    let (Some(target), Some(prompt)) = (v["target"].as_str(), v["prompt"].as_str()) else { return };
    if v["token"] != token || !valid_target(target) {
        return;
    }
    let answer = ask(target, prompt).recv_timeout(Duration::from_secs(600)).ok().flatten();
    _ = writeln!(&stream, "{}", json!({ "answer": answer }));
}

fn reusable(prompt: &str) -> bool {
    // names of hosts, users and key files can hold these words too
    let said: Vec<String> = prompt.split_whitespace().filter(|w| !w.contains(['@', '/', '\\'])).map(str::to_lowercase).collect();
    let said = said.join(" ").replace("one-time", "otp").replace("one time", "otp");
    !said.split(|c: char| !c.is_alphanumeric()).any(|w| ["otp", "code", "codes", "passcode", "token", "pin", "2fa", "mfa", "authenticator", "verification"].contains(&w))
}

fn ask(target: &str, prompt: &str) -> mpsc::Receiver<Option<String>> {
    let prompt: String = prompt.chars().filter(|c| *c == '\n' || !c.is_control()).take(2000).collect();
    let secret = !prompt.contains("(yes/no");
    let (tx, rx) = mpsc::channel();
    let mut a = asks();
    match (a.declined.contains(target), a.saved.get(&(target.into(), prompt.clone())).filter(|_| secret)) {
        (true, _) => _ = tx.send(None),
        (_, Some(p)) => _ = tx.send(Some(p.clone())),
        _ => match a.list.iter_mut().find(|q| q.target == target && q.prompt == prompt) {
            Some(q) => q.wait.push(tx),
            None => {
                a.next += 1;
                let id = a.next;
                a.list.push(Ask { id, target: target.into(), prompt, secret, wait: vec![tx] });
            }
        },
    }
    rx
}

pub struct Question {
    pub id: u64,
    pub target: String,
    pub prompt: String,
    pub secret: bool,
    pub refused: bool,
}

pub fn question() -> Option<Question> {
    let a = asks();
    a.list.first().map(|q| Question { id: q.id, target: q.target.clone(), prompt: q.prompt.clone(), secret: q.secret, refused: a.refused.contains(&q.target) })
}

pub fn answer(id: u64, reply: Option<String>) {
    let mut a = asks();
    let Some(i) = a.list.iter().position(|q| q.id == id) else { return };
    let q = a.list.remove(i);
    match &reply {
        Some(p) if q.secret => {
            if reusable(&q.prompt) {
                a.saved.insert((q.target.clone(), q.prompt.clone()), p.clone());
            }
            a.refused.remove(&q.target);
        }
        None => _ = a.declined.insert(q.target.clone()),
        _ => {}
    }
    for w in q.wait {
        _ = w.send(reply.clone());
    }
}

pub fn forget(target: &str) {
    let mut a = asks();
    let known = a.saved.len();
    a.saved.retain(|k, _| k.0 != target);
    if a.saved.len() < known {
        a.refused.insert(target.into());
    }
}

pub fn retry(target: &str) {
    asks().declined.remove(target);
}

pub fn has_password(target: &str) -> bool {
    asks().saved.keys().any(|k| k.0 == target)
}

pub fn demo_ask(kind: &str) {
    let prompt = match kind {
        "hostkey" => "The authenticity of host 'devbox.local (192.0.2.10)' can't be established.\nED25519 key fingerprint is SHA256:p3Xb0Rk2mJ8vQ1tW7yNcD5eHfL9sA4uZ6oG0iKqTr2E.\nThis key is not known by any other names.\nAre you sure you want to continue connecting (yes/no/[fingerprint])?",
        _ => "dev@devbox.local's password:",
    };
    drop(ask("dev@devbox.local", prompt));
}

pub fn askpass_client() -> Option<i32> {
    let spec = std::env::var("NOVA_ASKPASS").ok()?;
    let prompt = std::env::args().nth(1)?;
    let mut parts = spec.splitn(3, ' ');
    let (port, token, target) = (parts.next()?.parse::<u16>().ok()?, parts.next()?, parts.next()?);
    let asked = || {
        let mut s = TcpStream::connect(("127.0.0.1", port)).ok()?;
        writeln!(s, "{}", json!({ "token": token, "target": target, "prompt": prompt })).ok()?;
        let mut line = String::new();
        BufReader::new(s).read_line(&mut line).ok()?;
        serde_json::from_str::<Value>(&line).ok()?["answer"].as_str().map(String::from)
    };
    Some(match asked() {
        Some(a) => {
            println!("{a}");
            0
        }
        None => 1,
    })
}

pub fn parse_sessions(remote: &Remote, text: &str, now: SystemTime) -> Vec<Agent> {
    let mut out = Vec::new();
    for block in text.split("@@nova ").skip(1) {
        let (head, body) = block.split_once('\n').unwrap_or((block, ""));
        let Some((file, secs)) = head.trim().rsplit_once(' ') else { continue };
        let id = file.rsplit('/').next().and_then(|n| n.strip_suffix(".jsonl")).unwrap_or_default();
        let written = secs.parse().ok().map(|s| UNIX_EPOCH + Duration::from_secs(s));
        let fresh = written.is_some_and(|w| now.duration_since(w).unwrap_or_default() < crate::agents::fade_time());
        if id.len() != 36 || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') || !fresh {
            continue;
        }
        let mut store = Store::default();
        let mut folder = None;
        for line in body.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
            if folder.is_none() {
                folder = v["cwd"].as_str().filter(|c| valid_folder(c)).map(|c| remote.path(c));
                if let Some(f) = &folder {
                    store.apply(id, AgentEvent::Init { source: Source::External, folder: f.clone(), model: String::new(), mode: String::new() });
                }
            }
            if folder.is_some() {
                store.apply_line(id, &v);
            }
        }
        let Some(mut a) = store.agents.into_iter().find(|a| a.id == id) else { continue };
        if a.title.is_empty() {
            a.title = a.messages.iter().find(|m| m.user).map_or(String::new(), |m| crate::agents::named(&m.text));
        }
        let ended = written.map(|w| a.last_said().map_or(w, |said| said.min(w)));
        if ended.is_some_and(|e| now.duration_since(e).unwrap_or_default() >= crate::agents::fade_time()) {
            continue;
        }
        (a.status, a.ended) = (Status::Done, ended);
        out.push(a);
    }
    out
}

pub fn sessions(host: &Host) -> Vec<Agent> {
    let folder = host.remote.path("~");
    let got = output(&folder, &["sh", "-c", SESSIONS], None).ok().filter(|o| o.status.success());
    got.map_or_else(Vec::new, |o| parse_sessions(&host.remote, &String::from_utf8_lossy(&o.stdout), SystemTime::now()))
}

pub fn distros(raw: &[u8]) -> Vec<String> {
    let wide: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&wide).lines().map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}' || c == '\0').to_string()).filter(|d| valid_distro(d)).collect()
}

pub fn wsl(args: &[&str]) -> Command {
    let mut cmd = Command::new("wsl.exe");
    cmd.args(args);
    hidden(&mut cmd);
    cmd
}

pub fn list_distros() -> Vec<String> {
    wsl(&["-l", "-q"]).output().map_or_else(|_| Vec::new(), |o| distros(&o.stdout))
}

fn detect(hub: &Hub, folder: &Path) {
    let home = split(folder).map_or_else(PathBuf::new, |(r, _)| r.path("~"));
    let out = output(&home, &["sh", "-c", "claude --version && echo @@nova && claude auth status --json"], None);
    let text = out.as_ref().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let (version, status) = text.split_once("@@nova").unwrap_or((&text, ""));
    let status = serde_json::from_str::<Value>(status.trim()).unwrap_or_default();
    let who = status["email"].as_str().filter(|e| e.len() <= 200 && !e.chars().any(char::is_control)).map(str::to_string);
    let mut s = setup::lock(hub);
    let reached = out.is_ok_and(|o| o.status.code() != Some(255));
    (s.version, s.signed_in, s.account, s.checked, s.checking) = (setup::version(version), status["loggedIn"] == true, who, true, false);
    s.failed = (!reached).then(|| (Job::Install, "Could not reach this remote: check the address, the network and the key or password".into()));
}

pub fn check(hub: &Hub, folder: PathBuf) {
    if cfg!(test) || std::mem::replace(&mut setup::lock(hub).checking, true) {
        return;
    }
    let hub = hub.clone();
    std::thread::spawn(move || detect(&hub, &folder));
}

pub fn start(hub: &Hub, job: Job, folder: PathBuf) {
    let Some(h) = host(&folder) else { return };
    let argv: &[&str] = match job {
        Job::Install => &["sh", "-c", INSTALL],
        Job::SignIn => &["claude", "auth", "login"],
        Job::Update => &["claude", "update"],
        Job::SignOut => &["claude", "auth", "logout"],
    };
    let (line, env) = console_line("ssh", &h, None, Some(argv));
    setup::run(hub, job, line, env, move |hub| detect(hub, &folder));
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOSTILE: [&str; 9] = ["plain", "it's", "a b", "$(rm -rf ~)", "`id`", "x; reboot", "\"q\" \\ back", "new\nline", "'; echo pwned; '"];

    // reads a POSIX shell word list the way sh does for single quotes, backslashes and blanks, and fails on anything else a shell would act on
    fn words(line: &str) -> Option<Vec<String>> {
        let (mut out, mut word, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            match (quoted, c) {
                (true, '\'') => quoted = false,
                (true, c) => word.push(c),
                (false, '\'') => (quoted, any) = (true, true),
                (false, '\\') => (word, any) = (word + &chars.next()?.to_string(), true),
                (false, ' ') if any => (out, word, any) = ([out, vec![std::mem::take(&mut word)]].concat(), String::new(), false),
                (false, ' ') => {}
                (false, c) if c.is_ascii_alphanumeric() || "-_./=".contains(c) => (word, any) = (word + &c.to_string(), true),
                _ => return None,
            }
        }
        (!quoted).then(|| [out, if any { vec![word] } else { vec![] }].concat())
    }

    #[test]
    fn every_argument_reaches_the_remote_shell_as_one_quoted_word() {
        for s in HOSTILE {
            assert_eq!(words(&quote(s)), Some(vec![s.to_string()]), "{s:?}");
        }
        let all: Vec<String> = HOSTILE.iter().map(|s| quote(s)).collect();
        assert_eq!(words(&all.join(" ")), Some(HOSTILE.map(String::from).to_vec()));
        let line = script(Some("/srv/it's here"), Some(&HOSTILE), &[("CLAUDE_CODE_X".into(), "1; rm".into()), ("ANTHROPIC_API_KEY".into(), "sk-secret".into())]);
        let (head, run) = line.split_once("&& exec ").unwrap();
        assert_eq!(words(run), Some(HOSTILE.map(String::from).to_vec()), "{line}");
        assert!(head.contains("cd '/srv/it'\\''s here' ") && head.contains("export CLAUDE_CODE_X='1; rm';"), "{head}");
        assert!(!line.contains("sk-secret"), "keys and tokens never go to the remote command line");
        assert_eq!(script(Some("~/my code"), Some(&["git", "status"]), &[]), "PATH=\"$HOME/.local/bin:$PATH\"; cd ~/'my code' && exec 'git' 'status'");
        assert!(script(Some("~"), None, &[]).ends_with("; exec \"${SHELL:-sh}\" -l"));
    }

    #[test]
    fn remote_targets_and_folders_are_checked_before_they_reach_ssh() {
        for good in ["dev", "joe@devbox.local", "a_b-1.example.com", "u@10.0.0.2"] {
            assert!(valid_target(good), "{good}");
        }
        for bad in ["", "-oProxyCommand=calc", "joe@-x", "a b", "a;b", "a@b@c", "@host", "joe@", "h$(id)", "h`x`", "a\nb", "a:22"] {
            assert!(!valid_target(bad), "{bad:?}");
        }
        assert!(valid_distro("Ubuntu-24.04") && !valid_distro("-d") && !valid_distro("Ubuntu 24") && !valid_distro("x;y"));
        assert!(valid_folder("/home/joe/it's") && valid_folder("~") && valid_folder("~/a") && !valid_folder("relative") && !valid_folder("~joe") && !valid_folder("/a\nb"));
        assert_eq!(split(Path::new("ssh://-oProxyCommand=calc/home")), None);
        assert_eq!(split(Path::new("ssh://joe@dev:0/x")), None);
        assert_eq!(split(Path::new("C:\\work\\nova")), None);
    }

    #[test]
    fn a_folder_reached_through_the_wsl_share_names_its_distro() {
        let of = |p: &str| distro_of(Path::new(p));
        assert_eq!(of(r"\\wsl.localhost\Ubuntu-24.04\home\u\code"), Some("Ubuntu-24.04".into()));
        assert_eq!(of(r"\\WSL$\Debian"), Some("Debian".into()));
        assert_eq!(of("//wsl.localhost/Ubuntu/home"), Some("Ubuntu".into()));
        assert_eq!((of(r"\\server\share\x"), of(r"\\wsl.localhost\"), of("wsl://Ubuntu/home"), of("/home/u")), (None, None, None, None));
    }

    #[test]
    fn a_remote_folder_round_trips_through_its_path() {
        let ssh = Remote::Ssh { target: "joe@dev".into(), port: Some(2222) };
        let wsl = Remote::Wsl { distro: "Ubuntu-24.04".into() };
        for (r, f) in [(&ssh, "/home/joe/a b"), (&ssh, "~"), (&ssh, "~/code"), (&wsl, "/home/joe"), (&wsl, "/")] {
            assert_eq!(split(&r.path(f)), Some((r.clone(), f.to_string())), "{f}");
        }
        assert_eq!(ssh.path("/srv/api"), PathBuf::from("ssh://joe@dev:2222/srv/api"));
        assert_eq!(crate::config::folder_name(&ssh.path("/srv/api")).as_deref(), Some("api (joe@dev)"), "a remote folder always names its machine");
        let joined = ssh.path("/srv/api").join("src/main.rs");
        assert_eq!(split(&joined).map(|s| s.1).as_deref(), Some("/srv/api/src/main.rs"), "a joined path keeps working");
        assert_eq!(locate(&ssh.path("/srv/api"), "/srv/api/src/a.rs"), Some(ssh.path("/srv/api/src/a.rs")));
        assert_eq!(locate(&ssh.path("/srv/api"), "src/a.rs"), Some(ssh.path("/srv/api/src/a.rs")));
        assert_eq!(locate(Path::new("C:\\work"), "src/a.rs"), None);
        let args = ["--chrome", "--add-dir", "C:\\work", "--settings", r#"{"fastMode":true}"#, "--worktree"].map(String::from);
        assert_eq!(trim_args(&ssh.path("/srv"), &args), ["--no-chrome", "--settings", r#"{"fastMode":true}"#], "local folders and the local browser stay local");
        assert_eq!(trim_args(Path::new("C:\\work"), &args), args);
        let dirs: Vec<String> = [ssh.path("/srv/it's $(id)"), wsl.path("/home/joe"), "C:\\work".into()].iter().flat_map(|d| ["--add-dir".to_string(), d.to_string_lossy().into_owned()]).collect();
        let sent = trim_args(&ssh.path("/srv"), &dirs);
        assert_eq!(sent, ["--add-dir", "/srv/it's $(id)"], "an extra folder goes only to a chat on its own machine");
        let line = script(Some("/srv"), Some(&sent.iter().map(String::as_str).collect::<Vec<_>>()), &[]);
        assert_eq!(words(line.split_once("&& exec ").unwrap().1), Some(sent), "and as one quoted word");
        assert_eq!(trim_args(&wsl.path("/x"), &dirs), ["--add-dir", "/home/joe"]);
        assert_eq!(trim_args(Path::new("C:\\else"), &dirs), ["--add-dir", "C:\\work"], "a chat on this computer gets no remote folder");
        assert_eq!(local(&wsl.path("/home/joe/a.rs")), Some(PathBuf::from(r"\\wsl.localhost\Ubuntu-24.04\home\joe\a.rs")), "WSL files open through the distro's share");
        assert_eq!(local(&ssh.path("/srv/a.rs")), None, "SSH files have no local path");
        assert_eq!(local(Path::new("C:\\a.rs")), Some(PathBuf::from("C:\\a.rs")));
    }

    #[test]
    fn commands_for_ssh_and_wsl_quote_the_remote_line_and_keep_the_target_after_the_options() {
        let ssh = Host { name: "dev".into(), remote: Remote::Ssh { target: "joe@dev".into(), port: Some(2222) }, folder: "~".into(), password: true };
        let cmd = build("C:\\fake\\ssh.exe", &ssh, Some("/srv/it's"), Some(&["claude", "--resume", "$(id)"]), &[]);
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(cmd.get_program(), "C:\\fake\\ssh.exe", "the ssh program is a parameter, so a test can pass a fake one");
        assert_eq!(args[..3], ["-T", "-p", "2222"]);
        assert!(args.contains(&"NumberOfPasswordPrompts=1".to_string()) && !args.iter().any(|a| a.contains("StrictHostKeyChecking")));
        let dash = args.iter().position(|a| a == "--").unwrap();
        assert_eq!((args[dash + 1].as_str(), args.len()), ("joe@dev", dash + 3), "the target comes after -- and the remote line is one argument");
        let remote = words(&args[dash + 2]).unwrap();
        assert_eq!(remote[..2], ["sh", "-lc"]);
        let (_, run) = remote[2].split_once("&& exec ").unwrap();
        assert_eq!(words(run), Some(vec!["claude".to_string(), "--resume".into(), "$(id)".into()]));
        let keys = Host { password: false, ..ssh.clone() };
        let args: Vec<String> = build("ssh", &keys, None, Some(&["true"]), &[]).get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert!(args.contains(&"PasswordAuthentication=no".to_string()), "a key remote never falls back to a password prompt");
        let wsl = Host { name: "u".into(), remote: Remote::Wsl { distro: "Ubuntu-24.04".into() }, folder: "/".into(), password: false };
        let cmd = build("ssh", &wsl, Some("/tmp/x y"), Some(&["git", "status"]), &[]);
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(cmd.get_program(), "wsl.exe");
        assert_eq!(args[..5], ["-d", "Ubuntu-24.04", "--exec", "sh", "-lc"]);
        assert!(args[5].ends_with("cd '/tmp/x y' && exec 'git' 'status'"));
        let native = |l: String| if cfg!(windows) { l } else { words(&l).unwrap().iter().map(|w| win_quote(w)).collect::<Vec<_>>().join(" ") };
        let (line, env) = console_line("ssh", &ssh, Some("~/a b"), None);
        let line = native(line);
        assert!(line.starts_with("ssh -t -p 2222 ") && line.contains(" -- joe@dev \"sh -lc '") && env.is_empty(), "{line}");
        let login = native(shell_line(&ssh.remote.path("/srv"), Some(&["claude", "mcp", "login", "my server"])).unwrap().0);
        assert!(login.contains(r"exec '\''claude'\'' '\''mcp'\'' '\''login'\'' '\''my server'\''"), "connector sign-in runs on the remote: {login}");
        assert_eq!(shell_line(Path::new("C:\\work"), None), None);
        assert_eq!(win_quote("a\"b\\"), "\"a\\\"b\\\\\"");
        assert_eq!(win_quote("plain"), "plain");
    }

    #[test]
    fn a_password_is_kept_in_memory_only_until_a_login_with_it_is_refused() {
        let target = "tester@askpass.test";
        let _one = ASKING.lock().unwrap_or_else(|e| e.into_inner());
        let rx = ask(target, "tester@askpass.test's password:");
        let again = ask(target, "tester@askpass.test's password:");
        let q = question().filter(|q| q.target == target).expect("the prompt waits for an answer");
        assert!(q.secret && !q.refused);
        answer(q.id, Some("hunter2".into()));
        assert_eq!((rx.recv().unwrap(), again.recv().unwrap()), (Some("hunter2".into()), Some("hunter2".into())), "two commands asking at once get one question");
        assert_eq!(ask(target, "tester@askpass.test's password:").recv().unwrap().as_deref(), Some("hunter2"), "the next command does not ask again");
        let host = ask(target, "Are you sure you want to continue connecting (yes/no/[fingerprint])?");
        let q = question().filter(|q| q.target == target).unwrap();
        assert!(!q.secret, "a host key is a question, never answered by itself");
        answer(q.id, Some("no".into()));
        assert_eq!(host.recv().unwrap().as_deref(), Some("no"));
        forget(target);
        assert!(!has_password(target));
        drop(ask(target, "tester@askpass.test's password:"));
        let q = question().filter(|q| q.target == target).unwrap();
        assert!(q.refused, "after one refusal it asks again and says why");
        answer(q.id, None);
        assert_eq!(ask(target, "tester@askpass.test's password:").recv().unwrap(), None, "a cancelled prompt is not asked again until Reconnect");
        retry(target);
        assert!(!asks().declined.contains(target));
        let ssh = Host { name: "t".into(), remote: Remote::Ssh { target: target.into(), port: None }, folder: "~".into(), password: true };
        let cmd = build("ssh", &ssh, None, Some(&["true"]), &[]);
        assert!(!format!("{cmd:?}").contains("hunter2"), "the password is in no command line or environment");
        asks().list.retain(|q| q.target != target);
    }

    #[test]
    fn a_saved_password_answers_only_the_prompt_it_was_typed_for() {
        for (prompt, again) in [("dev@box's password: ", true), ("Enter passphrase for key '/k': ", true), ("Verification code: ", false), ("One-time password (OTP): ", false), ("PIN: ", false), ("Passcode or option (1-3): ", false), ("Enter one-time password: ", false), ("joe@vscode-box's password: ", true), ("Enter passphrase for key 'C:\\code\\id': ", true), ("Passwort: ", true)] {
            assert_eq!(reusable(prompt), again, "{prompt}");
        }
    }

    #[test]
    fn one_refused_login_on_any_path_forgets_the_password() {
        let target = "tester@refused.test";
        let folder = Remote::Ssh { target: target.into(), port: None }.path("/srv");
        let keep = |p: &str| {
            asks().saved.insert((target.into(), "password:".into()), p.into());
        };
        keep("hunter2");
        refused(&folder, "cat: /srv/x: Permission denied");
        assert!(has_password(target), "a file the remote user cannot read is not a refused login");
        refused(&folder, "tester@refused.test: Permission denied (publickey,password).");
        assert!(!has_password(target));
        keep("hunter3");
        let mut watch = watch_refusal(&[("NOVA_ASKPASS".into(), format!("1 token {target}"))]).expect("a console that can ask for a password watches for a refusal");
        watch(&b"tester@refused.test: Permission den"[..]);
        assert!(has_password(target));
        watch(&b"ied (password).\r\n"[..]);
        assert!(!has_password(target), "a refusal split across two reads still counts");
        assert!(watch_refusal(&[]).is_none());
        asks().refused.remove(target);
    }

    #[test]
    fn a_remote_save_lands_whole_or_not_at_all_and_a_rewind_finds_its_parent() {
        let sh = Path::new(r"C:\Program Files\Git\bin\sh.exe");
        if !sh.exists() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("nova-remote-sh-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".claude/projects/-srv")).unwrap();
        let unix = |p: &Path| p.to_string_lossy().replace('\\', "/");
        let run = |script: &str, args: &[&str], input: &[u8]| {
            let mut cmd = Command::new(sh);
            hidden(&mut cmd);
            let mut child = cmd.args(["-c", script, "sh"]).args(args).env("HOME", unix(&dir)).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            child.stdin.take().unwrap().write_all(input).unwrap();
            child.wait_with_output().unwrap()
        };
        let file = dir.join("a b.txt");
        std::fs::write(&file, "old text\n").unwrap();
        let cut = run(SAVE, &[&unix(&file), "100"], b"new");
        assert!(!cut.status.success() && String::from_utf8_lossy(&cut.stderr).contains("did not arrive whole"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "old text\n", "a save cut short leaves the file as it was");
        assert!(run(SAVE, &[&unix(&file), "9"], b"new text\n").status.success());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new text\n");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "the temporary file is removed");
        let id = "11111111-1111-4111-8111-111111111111";
        std::fs::write(dir.join(format!(".claude/projects/-srv/{id}.jsonl")), "{\"uuid\":\"a\",\"parentUuid\":null}\n{\"uuid\":\"b\",\"parentUuid\":\"a\"}\n{\"uuid\":\"c\",\"parentUuid\":\"b\"}\n").unwrap();
        let found = run(PARENT, &[id, "b"], b"");
        assert_eq!(crate::agents::export::parent_in(&String::from_utf8_lossy(&found.stdout), "b").as_deref(), Some("a"));
        assert_eq!(run(PARENT, &["22222222-2222-4222-8222-222222222222", "b"], b"").status.code(), Some(3), "no transcript there");
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_of_a_remote_come_back_byte_for_byte_in_one_answer() {
        let r = Remote::Wsl { distro: "Ubuntu".into() };
        let paths = ["/a", "/gone", "/b"].map(|f| r.path(f));
        let raw = b"5 100\n\0\n- 0- 0\n3 7\nend";
        let got = parse_files(&paths, raw).unwrap();
        assert_eq!((got.get(&paths[0]), got.get(&paths[1]), got.get(&paths[2])), (Some(&(b"\0\n- 0".to_vec(), 100)), None, Some(&(b"end".to_vec(), 7))));
        assert!(parse_files(&paths, &raw[..raw.len() - 1]).is_none() && parse_files(&paths[..2], raw).is_none(), "a short or long answer is refused whole");
    }

    #[test]
    fn remote_sessions_are_read_from_the_listing_and_old_ones_are_left_out() {
        let wsl = Remote::Wsl { distro: "Ubuntu-24.04".into() };
        let now = SystemTime::now();
        let secs = now.duration_since(UNIX_EPOCH).unwrap().as_secs();
        let user = r#"{"type":"user","cwd":"/home/joe/api","sessionId":"x","message":{"role":"user","content":"Fix the login page"}}"#;
        let text = format!("@@nova -home-joe-api/11111111-1111-4111-8111-111111111111.jsonl {secs}\n{{\"type\":\"queue-operation\"}}\n{user}\n@@nova -home-joe-api/22222222-2222-4222-8222-222222222222.jsonl 1000\n{user}\n@@nova bad/../x.jsonl {secs}\n{user}\n");
        let found = parse_sessions(&wsl, &text, now);
        assert_eq!(found.len(), 1, "an old session and a bad name are skipped");
        let a = &found[0];
        assert_eq!((a.id.as_str(), a.folder.clone(), a.title.as_str(), a.status, a.source), ("11111111-1111-4111-8111-111111111111", wsl.path("/home/joe/api"), "Fix the login page", Status::Done, Source::External));
        assert_eq!(distros(&"Ubuntu-24.04\r\ndocker-desktop\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()), ["Ubuntu-24.04", "docker-desktop"]);
    }

    #[test]
    fn a_session_the_desktop_app_ran_over_ssh_is_given_its_remote() {
        let host = |name: &str, folder: &str| Host { name: name.into(), remote: Remote::Ssh { target: format!("u@{name}"), port: None }, folder: folder.into(), password: false };
        let one = [host("box", "~")];
        assert_eq!(adopt(Path::new("/home/u/code"), &one), Some(one[0].remote.path("/home/u/code")), "the only SSH remote takes it");
        let two = [host("a", "/srv"), host("b", "/home/u")];
        assert_eq!(adopt(Path::new("/home/u/code"), &two), Some(two[1].remote.path("/home/u/code")), "the remote whose folder holds it");
        assert_eq!(adopt(Path::new("/opt/x"), &two), None, "two remotes and no match: Nova does not guess");
        assert_eq!(adopt(Path::new("C:\\work"), &one), None);
    }
}
