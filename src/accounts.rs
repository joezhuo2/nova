use crate::agents::acp::{self, PROVIDERS, Provider};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const DEFAULT: &str = "Claude subscription";
pub const KINDS: [&str; 4] = ["Claude login", "API key", "Bedrock", "Vertex"];
const HEAD: &str = "# Nova account: ";
const KEY_TARGET: &str = "nova/";
#[cfg(windows)]
pub const STORE: &str = "Windows Credential Manager";
#[cfg(target_os = "macos")]
pub const STORE: &str = "the macOS Keychain";
#[cfg(all(unix, not(target_os = "macos")))]
pub const STORE: &str = "the system keyring";

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub name: String,
    pub kind: String,
}

impl Account {
    pub fn provider(&self) -> &'static str {
        PROVIDERS.iter().find(|p| self.kind == login_kind(p)).map_or(CLAUDE, |p| p.id)
    }

    pub fn key(&self) -> String {
        join(self.provider(), Some(&self.name))
    }
}

pub const CLAUDE: &str = "claude";

pub struct Login {
    id: &'static str,
    var: &'static str,
    dir: &'static str,
    inside: &'static str,
    files: &'static [&'static str],
    folders: &'static [&'static str],
}

const LOGINS: [Login; 6] = [
    Login { id: "codex", var: "CODEX_HOME", dir: ".codex", inside: "", files: &["config.toml", "AGENTS.md", "AGENTS.override.md", "hooks.json"], folders: &["skills", "prompts", "rules", "agents"] },
    Login { id: "gemini", var: "GEMINI_CLI_HOME", dir: "", inside: ".gemini", files: &[SETTINGS, "GEMINI.md", "trustedFolders.json"], folders: &["skills", "commands", "extensions", "policies", "agents"] },
    Login { id: "qwen", var: "QWEN_HOME", dir: ".qwen", inside: "", files: &[SETTINGS, "QWEN.md", "output-language.md"], folders: &["skills", "commands", "extensions", "agents"] },
    Login { id: "copilot", var: "COPILOT_HOME", dir: ".copilot", inside: "", files: &[SETTINGS, "mcp-config.json", "copilot-instructions.md"], folders: &["skills", "agents", "instructions", "hooks", "installed-plugins"] },
    Login { id: "grok", var: "GROK_HOME", dir: ".grok", inside: "", files: &["config.toml", "AGENTS.md"], folders: &["skills", "commands", "agents", "installed-plugins"] },
    Login { id: "opencode", var: "XDG_DATA_HOME", dir: ".local/share", inside: "", files: &[], folders: &[] },
];
const SETTINGS: &str = "settings.json";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub signed: bool,
    pub pays: Option<bool>,
    pub plan: Option<String>,
}

pub fn join(provider: &str, account: Option<&str>) -> String {
    match account.filter(|a| *a != main_name(provider)) {
        Some(a) => format!("{provider}/{a}"),
        None => provider.into(),
    }
}

pub fn split(key: &str) -> (&str, Option<&str>) {
    key.split_once('/').map_or((key, None), |(p, a)| (p, Some(a)))
}

pub fn main_name(provider: &str) -> String {
    PROVIDERS.iter().find(|p| p.id == provider).map_or(DEFAULT.into(), |p| format!("{} main login", p.name))
}

pub fn login_kind(p: &Provider) -> String {
    format!("{} login", p.name)
}

pub fn login(provider: &str) -> Option<&'static Login> {
    LOGINS.iter().find(|l| l.id == provider)
}

pub fn find(name: &str) -> Option<(&'static str, String)> {
    let mains = PROVIDERS.iter().filter(|p| login(p.id).is_some()).map(|p| (p.id, main_name(p.id)));
    list().into_iter().map(|a| (a.provider(), a.name)).chain(mains).find(|a| a.1.eq_ignore_ascii_case(name))
}

pub fn exists(name: &str) -> bool {
    file(name).is_some_and(|f| f.is_file())
}

pub fn gone(name: &str) -> bool {
    dir().is_some_and(|d| gone_from(&d, name))
}

fn gone_from(dir: &Path, name: &str) -> bool {
    std::fs::read_dir(dir).is_ok() && matches!(dir.join(format!("{name}.env")).try_exists(), Ok(false))
}

pub fn main_base(provider: &str, home: &Path) -> Option<PathBuf> {
    let l = login(provider)?;
    let own = std::env::var_os(l.var).filter(|v| !v.is_empty() && std::env::home_dir().as_deref() == Some(home));
    Some(own.map_or_else(|| home.join(l.dir), PathBuf::from))
}

pub fn base(provider: &str, name: &str) -> Option<PathBuf> {
    let l = login(provider)?;
    env(Some(name)).into_iter().rev().find(|(k, _)| k == l.var).map(|(_, v)| PathBuf::from(v))
}

pub fn bases(provider: &str) -> Vec<PathBuf> {
    let extra = list().into_iter().filter(|a| a.provider() == provider).filter_map(|a| base(provider, &a.name));
    std::env::home_dir().and_then(|h| main_base(provider, &h)).into_iter().chain(extra).collect()
}

pub fn homes() -> Vec<PathBuf> {
    let home = |a: Account| Some(base(a.provider(), &a.name)?.ancestors().nth(Path::new(login(a.provider())?.dir).components().count())?.to_path_buf());
    list().into_iter().filter_map(home).collect()
}

pub fn carry(name: &str) {
    let Some(a) = list().into_iter().find(|a| a.name == name) else { return };
    let (Some(l), Some(home)) = (login(a.provider()), std::env::home_dir()) else { return };
    if let (Some(from), Some(to)) = (main_base(l.id, &home), base(l.id, name)) {
        share(l, &from, &to);
    }
}

fn share(l: &Login, from: &Path, to: &Path) {
    _ = std::fs::create_dir_all(to);
    let (from, to) = (from.join(l.inside), to.join(l.inside));
    if from == to || l.files.is_empty() {
        return;
    }
    _ = std::fs::create_dir_all(&to);
    let when = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    for f in l.files {
        let (src, dst) = (from.join(f), to.join(f));
        if when(&src).is_none_or(|s| when(&dst).is_some_and(|d| d >= s)) {
            continue;
        }
        if *f == SETTINGS && matches!(l.id, "gemini" | "qwen") {
            if let Some(kept) = keep_auth(&json(&src), &json(&dst)) {
                _ = std::fs::write(&dst, kept);
            }
        } else {
            _ = std::fs::copy(&src, &dst);
        }
    }
    for d in l.folders {
        let (src, dst) = (from.join(d), to.join(d));
        if src.is_dir() && dst.symlink_metadata().is_err() {
            _ = link(&src, &dst);
        }
    }
}

fn keep_auth(main: &Value, own: &Value) -> Option<String> {
    let mut kept = main.clone();
    let o = kept.as_object_mut()?;
    match own["security"]["auth"].is_object() {
        true => {
            if !o.get("security").is_some_and(Value::is_object) {
                o.insert("security".into(), serde_json::json!({}));
            }
            o["security"]["auth"] = own["security"]["auth"].clone();
        }
        false => _ = o.get_mut("security").and_then(Value::as_object_mut).map(|s| s.remove("auth")),
    }
    serde_json::to_string_pretty(&kept).ok()
}

pub fn json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let kept: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
    serde_json::from_str(&kept.join("\n")).unwrap_or_default()
}

#[cfg(unix)]
fn link(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(src, dst)
}

#[cfg(windows)]
fn link(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    let plain = |p: &Path| p.display().to_string().replace('/', "\\");
    let line = format!("/d /c mklink /J \"{}\" \"{}\"", plain(dst), plain(src));
    std::process::Command::new("cmd").raw_arg(line).creation_flags(0x0800_0000).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(drop)
}

fn paid(vars: &[(String, String)]) -> bool {
    vars.iter().any(|(k, v)| !v.is_empty() && v != "0" && (k.ends_with("_API_KEY") || k.ends_with("_AUTH_TOKEN") || k.starts_with("CLAUDE_CODE_USE_")))
}

fn claude(known: &Value, token: &Value) -> State {
    let (account, set) = (&known["oauthAccount"], |v: &Value| v.as_str().is_some_and(|s| !s.is_empty()));
    let pays = match account["organizationType"].as_str() {
        _ if set(&known["primaryApiKey"]) => Some(true),
        Some(kind) => Some(!kind.starts_with("claude_")),
        None => set(&token["claudeAiOauth"]["subscriptionType"]).then_some(false),
    };
    let said = token["claudeAiOauth"]["subscriptionType"].as_str().or_else(|| account["organizationType"].as_str()?.strip_prefix("claude_"));
    State { signed: account.is_object(), pays, plan: said.filter(|p| !p.is_empty() && pays != Some(true)).map(str::to_lowercase) }
}

fn claude_at(vars: &[(String, String)]) -> State {
    let own = vars.iter().rev().find(|v| v.0 == "CLAUDE_CONFIG_DIR").map(|v| PathBuf::from(&v.1));
    let home = std::env::home_dir().unwrap_or_default();
    let (known, token) = own.map_or_else(|| (home.clone(), home.join(".claude")), |d| (d.clone(), d));
    let found = claude(&json(&known.join(".claude.json")), &json(&token.join(".credentials.json")));
    State { pays: paid(vars).then_some(true).or(found.pays), ..found }
}

fn state(a: &Account) -> State {
    let vars = env(Some(&a.name));
    match PROVIDERS.iter().find(|p| p.id == a.provider()) {
        Some(p) => base(p.id, &a.name).map_or(State::default(), |b| State { pays: Some(paid(&vars) || acp::pays(p, &b)), ..of(p, &b, &plans()) }),
        None if a.name == DEFAULT => claude_at(&std::env::var("CLAUDE_CONFIG_DIR").ok().map(|d| ("CLAUDE_CONFIG_DIR".to_string(), d)).into_iter().chain(crate::config::launch_env()).collect::<Vec<_>>()),
        None if a.kind == KINDS[0] => claude_at(&vars),
        None => State { signed: true, pays: Some(true), plan: None },
    }
}

fn of(p: &Provider, base: &Path, plans: &Value) -> State {
    State { signed: acp::signed_at(p, base), pays: Some(acp::pays(p, base)), plan: if p.id == "codex" { acp::codex_plan(base) } else { plans[p.id].as_str().map(String::from) } }
}

fn mains(home: &Path, plans: &Value) -> HashMap<String, State> {
    let main = |p: &Provider| match main_base(p.id, home) {
        Some(base) => of(p, &base, plans),
        None => State { pays: None, ..of(p, Path::new(""), plans) },
    };
    PROVIDERS.iter().map(|p| (p.id.to_string(), main(p))).collect()
}

fn plans_file() -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("plans.json"))
}

fn plans() -> Value {
    plans_file().map_or(Value::Null, |f| json(&f))
}

fn plan_said(provider: &str, said: &str) -> Option<String> {
    let said = said.trim().to_lowercase();
    let plan = said.strip_prefix(provider).unwrap_or(&said).trim();
    (!plan.is_empty() && plan.len() <= 24 && plan.chars().all(|c| c.is_ascii_alphanumeric() || " +-_".contains(c))).then(|| plan.into())
}

pub fn heard_plan(provider: &str, said: &str) {
    let (Some(plan), Some(file), known) = (plan_said(provider, said), plans_file(), plans()) else { return };
    if known[provider] == plan.as_str() {
        return;
    }
    let mut all = known.as_object().cloned().unwrap_or_default();
    all.insert(provider.into(), plan.into());
    _ = std::fs::write(file, Value::Object(all).to_string());
}

pub fn states() -> HashMap<String, State> {
    let home = std::env::home_dir().unwrap_or_default();
    let mut all: HashMap<String, State> = list().iter().map(|a| (a.key(), state(a))).chain(mains(&home, &plans())).collect();
    let set: Vec<_> = ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX"].iter().filter_map(|k| Some((k.to_string(), std::env::var(k).ok()?))).chain(crate::config::launch_env()).collect();
    if paid(&set) {
        all.iter_mut().filter(|s| split(s.0).0 == CLAUDE).for_each(|s| (s.1.signed, s.1.pays) = (true, Some(true)));
    }
    all
}

fn dir() -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("accounts"))
}

fn file(name: &str) -> Option<PathBuf> {
    Some(dir()?.join(format!("{name}.env")))
}

pub fn folder() -> Option<PathBuf> {
    dir()
}

/// Letters, digits, spaces, dashes and underscores, so a name is a safe file name.
pub fn clean(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).collect::<String>().trim().to_string()
}

const NAME_CHARS: usize = 40;

pub fn refused(name: &str) -> Option<String> {
    let name = clean(name);
    let low = name.to_lowercase();
    let port = |p: &str| low.strip_prefix(p).is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n));
    if name.chars().count() > NAME_CHARS {
        return Some(format!("Use at most {NAME_CHARS} characters for the name"));
    }
    (["nul", "con", "prn", "aux"].contains(&low.as_str()) || port("com") || port("lpt")).then(|| format!("Windows reserves the name {name}: use another one"))
}

fn numbered(base: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") }).find(|n| !taken(n)).unwrap_or_default()
}

fn kind_of(text: &str) -> String {
    text.lines().next().and_then(|l| l.strip_prefix(HEAD)).unwrap_or("Env profile").trim().to_string()
}

/// The default subscription first, then every account file by name.
pub fn list() -> Vec<Account> {
    let mut found: Vec<Account> = dir()
        .filter(|_| !cfg!(test))
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            (path.extension()? == "env").then_some(())?;
            let name = path.file_stem()?.to_string_lossy().into_owned();
            Some(Account { kind: kind_of(&std::fs::read_to_string(&path).ok()?), name })
        })
        .collect();
    found.sort_by_key(|a| (PROVIDERS.iter().position(|p| p.id == a.provider()).map_or(0, |k| k + 1), a.name.to_lowercase()));
    found.insert(0, Account { name: DEFAULT.into(), kind: "Subscription".into() });
    found
}

/// Every Claude config folder in use: `~/.claude`, then the CLAUDE_CONFIG_DIR of Nova's own environment and of each account.
pub fn config_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = std::env::home_dir().map(|h| h.join(".claude")).into_iter().collect();
    let accounts = list().into_iter().filter_map(|a| std::fs::read_to_string(file(&a.name)?).ok()).flat_map(|t| crate::config::env_vars(&t));
    for (_, dir) in crate::config::launch_env().into_iter().chain(accounts).filter(|(k, _)| k == "CLAUDE_CONFIG_DIR") {
        let dir = PathBuf::from(dir);
        if !roots.contains(&dir) {
            roots.push(dir);
        }
    }
    roots
}

/// The variables an account sets for the agents Nova starts.
pub fn env(name: Option<&str>) -> Vec<(String, String)> {
    let Some(name) = name.filter(|n| *n != DEFAULT) else { return Vec::new() };
    let Some(text) = file(name).and_then(|f| std::fs::read_to_string(f).ok()) else { return Vec::new() };
    let mut vars = crate::config::env_vars(&text);
    if kind_of(&text) == "API key" {
        vars.extend(read_key(name).map(|k| ("ANTHROPIC_API_KEY".to_string(), k)));
    }
    vars
}

fn template(kind: &str, name: &str, folder: &str) -> Option<String> {
    let body = match kind {
        "Claude login" => format!("CLAUDE_CONFIG_DIR={}\n", dir()?.join(folder).display()),
        "API key" => format!("# The key is kept in {STORE} as {KEY_TARGET}{name}\n"),
        "Bedrock" => "CLAUDE_CODE_USE_BEDROCK=1\nAWS_REGION=us-east-1\nAWS_PROFILE=default\n".into(),
        "Vertex" => "CLAUDE_CODE_USE_VERTEX=1\nCLOUD_ML_REGION=us-east5\nANTHROPIC_VERTEX_PROJECT_ID=your-project-id\n".into(),
        _ => {
            let l = login(PROVIDERS.iter().find(|p| login_kind(p) == kind)?.id)?;
            format!("{}={}\n", l.var, dir()?.join(folder).join(l.dir).display())
        }
    };
    Some(format!("{HEAD}{kind}\n{body}"))
}

/// Writes a new account file; a name already taken gets a number after it.
pub fn create(kind: &str, name: &str) -> Result<(String, PathBuf), String> {
    if let Some(why) = refused(name) {
        return Err(why);
    }
    let base = Some(clean(name)).filter(|n| !n.is_empty() && n != DEFAULT).unwrap_or_else(|| kind.to_string());
    let taken: Vec<String> = list().into_iter().map(|a| a.name).chain(PROVIDERS.iter().map(|p| main_name(p.id))).map(|n| n.to_lowercase()).collect();
    let name = numbered(&base, |n| taken.contains(&n.to_lowercase()));
    let folder = numbered(&name, |n| dir().is_some_and(|d| d.join(n).exists()));
    let (Some(path), Some(text)) = (file(&name), template(kind, &name, &folder)) else { return Err(crate::config::DIR_UNSET.into()) };
    _ = path.parent().map(std::fs::create_dir_all);
    std::fs::write(&path, text).map_err(|e| format!("Could not save the account: {e}"))?;
    if let Some(at) = PROVIDERS.iter().find(|p| login_kind(p) == kind).and_then(|p| self::base(p.id, &name)) {
        _ = std::fs::create_dir_all(at);
        let made = name.clone();
        std::thread::spawn(move || carry(&made));
    }
    Ok((name, path))
}

/// Deletes an account's file and stored key; a login's folder stays.
pub fn remove(name: &str) {
    if let Some(f) = file(name) {
        _ = std::fs::remove_file(f);
    }
    keys::delete(&format!("{KEY_TARGET}{name}"), name);
}

fn read_key(name: &str) -> Option<String> {
    keys::read(&format!("{KEY_TARGET}{name}"), name)
}

fn write_key(name: &str, key: &str) -> bool {
    keys::write(&format!("{KEY_TARGET}{name}"), name, key)
}

pub fn has_key(target: &str, name: &str) -> bool {
    keys::read(target, name).is_some()
}

/// The OS asks for a name and the key, which goes to the OS's own key store; blocks, so call it off the UI thread.
pub fn prompt_api_key() -> Result<Option<String>, String> {
    let Some((name, key)) = keys::ask("API key", "User name names this account. Paste your Anthropic API key as the password")? else { return Ok(None) };
    if key.is_empty() {
        return Err("No key was given".into());
    }
    let (name, path) = create("API key", &name)?;
    if write_key(&name, &key) {
        Ok(Some(name))
    } else {
        _ = std::fs::remove_file(path);
        Err(format!("Could not save the key in {STORE}"))
    }
}

pub fn stored(target: &str, name: &str) -> Option<String> {
    keys::read(target, name)
}

pub fn forget(target: &str, name: &str) {
    keys::delete(target, name);
}

pub fn ask_for(target: &str, name: &str) -> Result<Option<String>, String> {
    let Some((_, key)) = keys::ask(name, &format!("Paste the key {name} asks for as the password; leave it empty to send none"))? else { return Ok(None) };
    let key: String = key.chars().filter(|c| !c.is_control()).collect();
    match key.is_empty() {
        true => keys::delete(target, name),
        false if keys::write(target, name, &key) => {}
        false => return Err(format!("Could not save the key in {STORE}")),
    }
    Ok(Some(name.into()))
}

#[cfg(windows)]
mod keys {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CREDUI_FLAGS_ALWAYS_SHOW_UI, CREDUI_FLAGS_DO_NOT_PERSIST, CREDUI_FLAGS_GENERIC_CREDENTIALS, CREDUI_INFOW,
        CredDeleteW, CredFree, CredReadW, CredUIPromptForCredentialsW, CredWriteW,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn delete(target: &str, _: &str) {
        let target = wide(target);
        unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
    }

    pub fn read(target: &str, _: &str) -> Option<String> {
        let target = wide(target);
        let mut cred: *mut CREDENTIALW = null_mut();
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) } == 0 {
            return None;
        }
        let key = unsafe { std::slice::from_raw_parts((*cred).CredentialBlob, (*cred).CredentialBlobSize as usize) };
        let key = String::from_utf8(key.to_vec()).ok();
        unsafe { CredFree(cred as *const _) };
        key
    }

    pub fn write(target: &str, name: &str, key: &str) -> bool {
        let (mut target, mut user) = (wide(target), wide(name));
        let mut blob = key.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: user.as_mut_ptr(),
            ..Default::default()
        };
        let ok = unsafe { CredWriteW(&cred, 0) } != 0;
        blob.fill(0);
        ok
    }

    pub fn ask(name: &str, about: &str) -> Result<Option<(String, String)>, String> {
        let (caption, message) = (wide("Nova: add an API key"), wide(&format!("{about}; it is kept in {}.", super::STORE)));
        let info = CREDUI_INFOW { cbSize: size_of::<CREDUI_INFOW>() as u32, hwndParent: null_mut(), pszMessageText: message.as_ptr(), pszCaptionText: caption.as_ptr(), hbmBanner: null_mut() };
        let target = wide("Nova API key");
        let (mut user, mut pass) = (vec![0u16; 514], vec![0u16; 1281]);
        user.iter_mut().zip(name.encode_utf16().take(256)).for_each(|(to, c)| *to = c);
        let mut save = 0;
        let flags = CREDUI_FLAGS_GENERIC_CREDENTIALS | CREDUI_FLAGS_ALWAYS_SHOW_UI | CREDUI_FLAGS_DO_NOT_PERSIST;
        let err = unsafe { CredUIPromptForCredentialsW(&info, target.as_ptr(), null(), 0, user.as_mut_ptr(), user.len() as u32, pass.as_mut_ptr(), pass.len() as u32, &mut save, flags) };
        let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]);
        let (name, key) = (text(&user), text(&pass).trim().to_string());
        pass.fill(0);
        match err {
            0 => Ok(Some((name, key))),
            1223 => Ok(None),
            e => Err(format!("The credential prompt failed ({e})")),
        }
    }
}

#[cfg(unix)]
mod keys {
    use std::io::Write;
    use std::process::{Command, Stdio};

    const TITLE: &str = "Nova: add an API key";
    #[cfg(target_os = "macos")]
    const MISSING: &str = "the security tool is missing";
    #[cfg(not(target_os = "macos"))]
    const MISSING: &str = "Nova keeps API keys with secret-tool and asks for them with zenity: install libsecret-tools and zenity";

    fn run(args: &[&str], input: Option<&str>) -> Result<String, String> {
        let tool = if cfg!(target_os = "macos") { "security" } else { "secret-tool" };
        let mut child = Command::new(tool).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| MISSING.to_string())?;
        if let (Some(mut stdin), Some(text)) = (child.stdin.take(), input) {
            _ = stdin.write_all(text.as_bytes());
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').to_string()).ok_or_else(|| format!("{tool} failed"))
    }

    pub fn delete(target: &str, name: &str) {
        _ = match cfg!(target_os = "macos") {
            true => run(&["delete-generic-password", "-s", target, "-a", name], None),
            false => run(&["clear", "service", target, "account", name], None),
        };
    }

    pub fn read(target: &str, name: &str) -> Option<String> {
        let found = match cfg!(target_os = "macos") {
            true => run(&["find-generic-password", "-s", target, "-a", name, "-w"], None),
            false => run(&["lookup", "service", target, "account", name], None),
        };
        found.ok().filter(|k| !k.is_empty())
    }

    // the key goes in on stdin, never on a command line other programs can read
    pub fn write(target: &str, name: &str, key: &str) -> bool {
        let stored = match cfg!(target_os = "macos") {
            true => plain(key) && run(&["-i"], Some(&format!("add-generic-password -U -s \"{target}\" -a \"{name}\" -w \"{key}\"\n"))).is_ok(),
            false => run(&["store", "--label", &format!("Nova {target}"), "service", target, "account", name], Some(key)).is_ok(),
        };
        stored && read(target, name).as_deref() == Some(key)
    }

    fn plain(key: &str) -> bool {
        key.chars().all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\\' | '\''))
    }

    pub fn ask(name: &str, about: &str) -> Result<Option<(String, String)>, String> {
        let out = if cfg!(target_os = "macos") {
            let name = format!("set n to text returned of (display dialog \"Name\" default answer \"{name}\" with title \"{TITLE}\")");
            let key = format!("set k to text returned of (display dialog \"{about}. It is kept in the macOS Keychain.\" default answer \"\" with hidden answer with title \"{TITLE}\")");
            Command::new("osascript").args(["-e", &name, "-e", &key, "-e", "return n & linefeed & k"]).output()
        } else {
            let text = format!("{about}; it is kept in the system keyring");
            Command::new("zenity").args(["--forms", "--title", TITLE, "--text", &text, "--add-entry", "Name", "--add-password", "API key"]).output()
        };
        let out = out.map_err(|_| MISSING.to_string())?;
        if !out.status.success() {
            return Ok(None);
        }
        let said = String::from_utf8_lossy(&out.stdout);
        let parts = if cfg!(target_os = "macos") { said.split_once('\n') } else { said.trim_end_matches('\n').rsplit_once('|') };
        Ok(parts.map(|(name, key)| (name.trim().to_string(), key.trim().to_string())))
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn only_a_plain_key_goes_through_the_keychain_prompt() {
            assert!(super::plain("sk-ant-api03-AbC_12"));
            assert!(!super::plain("sk\" -w \"x") && !super::plain("a b") && !super::plain("a\\b") && !super::plain("ü"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned_and_kinds_read_from_the_head_line() {
        assert_eq!(clean(" Work key: 2/.. "), "Work key 2");
        assert_eq!(kind_of(&template("Bedrock", "b", "b").unwrap()), "Bedrock");
        assert_eq!(kind_of("FOO=1"), "Env profile");
        assert!(template("Claude login", "Work", "Work 2").unwrap().trim_end().ends_with("Work 2"));
        assert!(env(Some(DEFAULT)).is_empty() && env(None).is_empty());
    }

    #[test]
    fn each_provider_login_gets_its_own_folder_variable_and_the_rest_have_none() {
        let line = |id: &str| {
            let p = PROVIDERS.iter().find(|p| p.id == id).unwrap();
            template(&login_kind(p), "Work", "Work").map(|t| t.lines().last().unwrap().replace('\\', "/"))
        };
        for (id, var, end) in [("codex", "CODEX_HOME", "Work/.codex"), ("gemini", "GEMINI_CLI_HOME", "Work"), ("qwen", "QWEN_HOME", "Work/.qwen"), ("copilot", "COPILOT_HOME", "Work/.copilot"), ("grok", "GROK_HOME", "Work/.grok"), ("opencode", "XDG_DATA_HOME", "Work/.local/share")] {
            let line = line(id).unwrap();
            assert!(line.starts_with(&format!("{var}=")) && line.trim_end_matches('/').ends_with(end), "{line}");
        }
        assert_eq!((line("kiro"), line("antigravity")), (None, None), "these keep one login for the whole computer");
        let a = |kind: &str| Account { name: "Work".into(), kind: kind.into() }.key();
        assert_eq!((a("Codex login"), a("Claude login"), a("API key")), ("codex/Work".into(), "claude/Work".into(), "claude/Work".into()));
        assert_eq!((join("codex", Some("Codex main login")), join(CLAUDE, Some(DEFAULT)), split("codex/Work")), ("codex".into(), "claude".into(), ("codex", Some("Work"))));
    }

    #[test]
    fn a_new_login_takes_the_settings_and_instructions_but_never_the_sign_in() {
        let root = std::env::temp_dir().join(format!("nova-login-share-{}", std::process::id()));
        let (from, to) = (root.join("main"), root.join("own"));
        std::fs::create_dir_all(from.join("skills/review")).unwrap();
        for (f, text) in [("config.toml", "model = \"gpt-6\""), ("AGENTS.md", "Be brief."), ("auth.json", "{\"tokens\": 1}"), ("skills/review/SKILL.md", "x")] {
            std::fs::write(from.join(f), text).unwrap();
        }
        let codex = login("codex").unwrap();
        share(codex, &from, &to);
        let read = |f: &str| std::fs::read_to_string(to.join(f)).ok();
        assert_eq!((read("config.toml").as_deref(), read("AGENTS.md").as_deref(), read("skills/review/SKILL.md").as_deref(), read("auth.json")), (Some("model = \"gpt-6\""), Some("Be brief."), Some("x"), None));
        let at = |p: &Path, secs: u64| std::fs::File::options().write(true).open(p).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
        std::fs::write(to.join("config.toml"), "own").unwrap();
        (at(&from.join("config.toml"), 1000), at(&to.join("config.toml"), 2000));
        share(codex, &from, &to);
        assert_eq!(read("config.toml").as_deref(), Some("own"), "a change made on the login stays until the main file changes");
        at(&from.join("config.toml"), 3000);
        share(codex, &from, &to);
        assert_eq!(read("config.toml").as_deref(), Some("model = \"gpt-6\""));
        _ = std::fs::remove_dir_all(&to);
        assert!(from.join("skills/review/SKILL.md").exists(), "removing the login folder leaves the shared skills");
        _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_login_keeps_its_own_way_to_sign_in_when_the_settings_are_carried_over() {
        let main = serde_json::json!({"ui": {"theme": "x"}, "security": {"auth": {"selectedType": "gemini-api-key"}, "folderTrust": true}});
        let kept = |own: Value| serde_json::from_str::<Value>(&keep_auth(&main, &own).unwrap()).unwrap();
        assert_eq!(kept(Value::Null), serde_json::json!({"ui": {"theme": "x"}, "security": {"folderTrust": true}}));
        assert_eq!(kept(serde_json::json!({"security": {"auth": {"selectedType": "oauth-personal"}}}))["security"]["auth"]["selectedType"], "oauth-personal");
        assert_eq!(keep_auth(&Value::Null, &main), None, "an unreadable file changes nothing");
    }

    #[test]
    fn a_key_or_a_cloud_account_counts_as_pay_per_use() {
        let vars = |k: &str, v: &str| paid(&[(k.to_string(), v.to_string())]);
        assert!(vars("ANTHROPIC_API_KEY", "x") && vars("CLAUDE_CODE_USE_BEDROCK", "1") && vars("CLAUDE_CODE_USE_VERTEX", "1") && vars("ANTHROPIC_AUTH_TOKEN", "x"));
        assert!(!vars("CLAUDE_CONFIG_DIR", "/w") && !vars("CODEX_HOME", "/w") && !vars("CLAUDE_CODE_USE_BEDROCK", "0"));
        let of = |kind: &str| state(&Account { name: "nova-no-such-account".into(), kind: kind.into() }).pays == Some(true);
        assert!(of("API key") && of("Bedrock") && of("Vertex") && of("Env profile"));
    }

    #[test]
    fn a_claude_login_counts_as_a_subscription_only_when_its_files_say_so() {
        let of = |known: Value, token: Value| Some(claude(&known, &token)).map(|s| (s.signed, s.pays)).unwrap();
        let kind = |t: &str| serde_json::json!({"oauthAccount": {"organizationType": t}});
        let plan = serde_json::json!({"claudeAiOauth": {"subscriptionType": "max"}});
        assert_eq!((of(kind("claude_max"), Value::Null), of(kind("api"), plan.clone())), ((true, Some(false)), (true, Some(true))), "a Console organisation pays per use");
        assert_eq!((of(serde_json::json!({"oauthAccount": {}}), plan), of(serde_json::json!({"oauthAccount": {}}), Value::Null)), ((true, Some(false)), (true, None)), "nothing known is said to be unknown");
        assert_eq!(of(serde_json::json!({"primaryApiKey": "x", "oauthAccount": {"organizationType": "claude_pro"}}), Value::Null), (true, Some(true)));
        assert!(!of(Value::Null, Value::Null).0);
        let named = |known: Value, token: Value| claude(&known, &token).plan;
        let sub = serde_json::json!({"claudeAiOauth": {"subscriptionType": "Max"}});
        assert_eq!([named(kind("claude_pro"), Value::Null), named(kind("claude_pro"), sub.clone()), named(kind("api"), sub), named(Value::Null, Value::Null)], [Some("pro".into()), Some("max".into()), None, None]);
    }

    #[test]
    fn a_saved_plan_is_read_for_a_provider_without_its_own_login_folder() {
        let all = mains(&std::env::temp_dir().join("nova-no-such-home"), &serde_json::json!({"kiro": "student"}));
        assert_eq!((all["kiro"].plan.as_deref(), all["kiro"].pays, all.len()), (Some("student"), None, PROVIDERS.len()));
    }

    #[test]
    fn a_plan_a_cli_names_loses_the_name_of_its_provider() {
        assert_eq!([plan_said("kiro", "KIRO STUDENT"), plan_said("kiro", "Kiro Pro+"), plan_said("kiro", "KIRO"), plan_said("kiro", "<b>")], [Some("student".into()), Some("pro+".into()), None, None]);
    }

    #[test]
    fn a_login_is_gone_only_when_its_folder_can_be_read_and_has_no_such_file() {
        let base = std::env::temp_dir().join(format!("nova-gone-{}", std::process::id()));
        assert!(!gone_from(&base, "Work"), "a folder that is not there says nothing");
        std::fs::create_dir_all(&base).unwrap();
        assert!(gone_from(&base, "Work"));
        std::fs::write(base.join("Work.env"), "A=1").unwrap();
        assert!(!gone_from(&base, "Work"));
        _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_name_windows_reserves_or_that_is_too_long_is_refused_and_a_used_folder_is_not_taken_over() {
        for name in ["NUL", "con", " Prn ", "aux", "COM1", "lpt9", "com¹"] {
            assert!(refused(name).is_some_and(|w| w.contains("reserves")), "{name}");
        }
        assert!(["Work", "COM", "COM10", "console", "", &"é".repeat(40)].iter().all(|n| refused(n).is_none()));
        assert!(refused(&"x".repeat(41)).is_some_and(|w| w.contains("40")));
        assert_eq!(numbered("Work", |n| ["Work", "Work 2"].contains(&n)), "Work 3");
    }

    #[test]
    #[ignore = "writes to the OS key store"]
    fn keys_round_trip_through_credential_manager() {
        let name = "nova-selftest";
        assert!(write_key(name, "sk-ant-test-ü"));
        assert_eq!(read_key(name).as_deref(), Some("sk-ant-test-ü"));
        remove(name);
        assert_eq!(read_key(name), None);
    }
}
