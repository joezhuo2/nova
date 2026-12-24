use std::path::Path;
#[cfg(unix)]
use crate::remote::quote;

#[cfg(windows)]
fn quote(arg: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => out.extend(std::iter::repeat_n('\\', std::mem::take(&mut slashes) + 1)),
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out.push('"');
    out
}

pub fn id(url: &str) -> Option<&str> {
    let tail = url.split("/code/").nth(1)?;
    let id = tail.split(['?', '#', '/']).next()?;
    (id.starts_with("session_") || id.starts_with("cse_")).then_some(id)
}

fn link(screen: &str) -> Option<String> {
    let at = screen.find("https://claude.ai/code/")?;
    let url = screen[at..].split(|c: char| c.is_whitespace() || c == '"' || c == ')').next()?;
    id(url).map(|id| format!("https://claude.ai/code/{id}"))
}

fn said(screen: &str) -> String {
    let lines: Vec<&str> = screen.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let error = lines.iter().position(|l| l.starts_with("Error") || l.contains("Couldn't") || l.contains("Not uploading"));
    match error {
        Some(i) => lines[i..].iter().take(3).copied().collect::<Vec<_>>().join(" "),
        None => lines.last().map_or("claude stopped without saying why".into(), |l| l.to_string()),
    }
}

fn created(screen: &str) -> Option<(String, String)> {
    let title = screen.lines().find_map(|l| l.trim().strip_prefix("Created cloud session:")).map(str::trim).unwrap_or_default();
    link(screen).map(|url| (url, title.to_string()))
}

pub fn start(folder: &Path, prompt: &str, env: &[(String, String)]) -> Result<(String, String), String> {
    if super::slash::auth_status(env).is_some_and(|s| s["loggedIn"] != true) {
        return Err("Not signed in to Claude: sign in from More > Manage > Installation, then send it again".into());
    }
    let line = format!("claude --cloud {}", quote(prompt));
    let mut t = crate::term::Term::run(folder, 400, 60, &line, env).map_err(|e| format!("Could not run claude: {e}"))?;
    let (start, mut trusted) = (std::time::Instant::now(), false);
    while t.alive() && start.elapsed().as_secs() < 180 {
        if !trusted && t.text().contains("Yes, I trust this folder") {
            t.write(b"\x1b[B");
            std::thread::sleep(std::time::Duration::from_millis(300));
            t.write(b"\r");
            trusted = true;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    let screen = t.text();
    match created(&screen) {
        Some(made) => Ok(made),
        None if t.alive() => Err(format!("No cloud session after 3 minutes: {}", said(&screen))),
        None => Err(said(&screen)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn arguments_are_quoted_for_the_windows_argv_parser() {
        assert_eq!(quote("Reply with ok"), r#""Reply with ok""#);
        assert_eq!(quote(r#"say "hi" in C:\dir\"#), r#""say \"hi\" in C:\dir\\""#);
        assert_eq!(quote(r#"a\"b"#), r#""a\\\"b""#);
    }

    #[test]
    fn the_session_link_and_errors_are_read_off_the_screen() {
        let screen = "Created cloud session: Acknowledgment\nView: https://claude.ai/code/session_01W8?from=cli&m=0\nResume with: claude --teleport session_01W8";
        assert_eq!(created(screen), Some(("https://claude.ai/code/session_01W8".into(), "Acknowledgment".into())));
        assert_eq!(id("claude.ai/code/cse_9x"), Some("cse_9x"));
        assert_eq!(id("https://claude.ai/code/onboarding"), None);
        assert_eq!(said("Welcome\nError: --cloud requires a claude.ai account.\nRun claude auth login.\n"), "Error: --cloud requires a claude.ai account. Run claude auth login.");
    }
}
