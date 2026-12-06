use super::Permission;
use serde_json::{Value, json};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};

pub struct Launch {
    pub folder: PathBuf,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mode: Option<String>,
    pub resume: Option<String>,
}

pub struct Driver {
    pub id: String,
    child: Child,
    stdin: ChildStdin,
    requests: u32,
}

fn uuid() -> String {
    let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let (a, b) = (random(), random());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        0x8000 | ((b >> 48) & 0x3fff),
        b & 0xffff_ffff_ffff
    )
}

impl Driver {
    pub fn spawn(launch: &Launch, on_line: impl Fn(&str, Option<Value>) + Send + 'static) -> io::Result<Driver> {
        let id = uuid();
        let mut cmd = Command::new("claude");
        cmd.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"]);
        cmd.args(["--session-id", &id, "--permission-prompts", "host", "--permission-prompt-tool", "stdio"]);
        for (flag, value) in [("--model", &launch.model), ("--effort", &launch.effort), ("--permission-mode", &launch.mode)] {
            if let Some(value) = value {
                cmd.args([flag, value]);
            }
        }
        if let Some(from) = &launch.resume {
            cmd.args(["--resume", from, "--fork-session"]);
        }
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000); // CREATE_NO_WINDOW: the release build has no console to share
        let mut child = cmd.current_dir(&launch.folder).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let stdout = child.stdout.take().expect("piped stdout");
        let stdin = child.stdin.take().expect("piped stdin");
        let reader_id = id.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(value) = serde_json::from_str(&line) {
                    on_line(&reader_id, Some(value));
                }
            }
            on_line(&reader_id, None);
        });
        let mut driver = Driver { id, child, stdin, requests: 0 };
        driver.control(json!({"subtype": "initialize"}))?;
        Ok(driver)
    }

    fn send(&mut self, line: Value) -> io::Result<()> {
        writeln!(self.stdin, "{line}")?;
        self.stdin.flush()
    }

    fn control(&mut self, request: Value) -> io::Result<()> {
        self.requests += 1;
        let request_id = format!("nova-{}", self.requests);
        self.send(json!({"type": "control_request", "request_id": request_id, "request": request}))
    }

    pub fn prompt(&mut self, text: &str) -> io::Result<()> {
        self.send(json!({"type": "user", "message": {"role": "user", "content": text}}))
    }

    pub fn set_model(&mut self, model: &str) -> io::Result<()> {
        self.control(json!({"subtype": "set_model", "model": model}))
    }

    pub fn set_mode(&mut self, mode: &str) -> io::Result<()> {
        self.control(json!({"subtype": "set_permission_mode", "mode": mode}))
    }

    pub fn interrupt(&mut self) -> io::Result<()> {
        self.control(json!({"subtype": "interrupt"}))
    }

    pub fn answer(&mut self, permission: &Permission, allow: bool) -> io::Result<()> {
        let response = if allow {
            json!({"behavior": "allow", "updatedInput": permission.input})
        } else {
            json!({"behavior": "deny", "message": "Denied in Nova."})
        };
        let body = json!({"subtype": "success", "request_id": permission.request_id, "response": response});
        self.send(json!({"type": "control_response", "response": body}))
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn session_ids_are_distinct_v4_uuids() {
        let (a, b) = (super::uuid(), super::uuid());
        assert_ne!(a, b);
        let parts: Vec<_> = a.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
        assert!(a[14..].starts_with('4') && matches!(&a[19..20], "8" | "9" | "a" | "b"));
    }
}
