use std::path::PathBuf;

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

fn kind_of(text: &str) -> String {
    text.lines().next().and_then(|l| l.strip_prefix(HEAD)).unwrap_or("Env profile").trim().to_string()
}

/// The default subscription first, then every account file by name.
pub fn list() -> Vec<Account> {
    let mut found: Vec<Account> = dir()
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
    found.sort_by_key(|a| a.name.to_lowercase());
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

fn template(kind: &str, name: &str) -> Option<String> {
    let body = match kind {
        "Claude login" => format!("CLAUDE_CONFIG_DIR={}\n", dir()?.join(name).display()),
        "API key" => format!("# The key is kept in {STORE} as {KEY_TARGET}{name}\n"),
        "Bedrock" => "CLAUDE_CODE_USE_BEDROCK=1\nAWS_REGION=us-east-1\nAWS_PROFILE=default\n".into(),
        _ => "CLAUDE_CODE_USE_VERTEX=1\nCLOUD_ML_REGION=us-east5\nANTHROPIC_VERTEX_PROJECT_ID=your-project-id\n".into(),
    };
    Some(format!("{HEAD}{kind}\n{body}"))
}

/// Writes a new account file; a name already taken gets a number after it.
pub fn create(kind: &str, name: &str) -> Result<(String, PathBuf), String> {
    let base = Some(clean(name)).filter(|n| !n.is_empty() && n != DEFAULT).unwrap_or_else(|| kind.to_string());
    let taken: Vec<String> = list().into_iter().map(|a| a.name.to_lowercase()).collect();
    let name = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") }).find(|n| !taken.contains(&n.to_lowercase())).unwrap_or(base);
    let (Some(path), Some(text)) = (file(&name), template(kind, &name)) else { return Err(crate::config::DIR_UNSET.into()) };
    _ = path.parent().map(std::fs::create_dir_all);
    std::fs::write(&path, text).map_err(|e| format!("Could not save the account: {e}"))?;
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
        assert_eq!(kind_of(&template("Bedrock", "b").unwrap()), "Bedrock");
        assert_eq!(kind_of("FOO=1"), "Env profile");
        assert!(template("Claude login", "Work").unwrap().contains("CLAUDE_CONFIG_DIR="));
        assert!(env(Some(DEFAULT)).is_empty() && env(None).is_empty());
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
