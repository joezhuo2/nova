use super::Permission;
use super::acp::{self, Msg};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

const TAIL: usize = 20;
pub const STARTED: &str = "nova_started";
pub const FAILED: &str = "nova_failed";

pub fn checkpoints(env: Vec<(String, String)>) -> Vec<(String, String)> {
    std::iter::once(("CLAUDE_CODE_ENABLE_SDK_FILE_CHECKPOINTING".to_string(), "1".to_string())).chain(env).collect()
}

type Tail = Arc<Mutex<VecDeque<String>>>;
type Say = Arc<dyn Fn(Option<Value>) + Send + Sync>;
type Begun = (Child, Box<dyn FnOnce()>);

#[derive(Default)]
struct Proc {
    child: Option<Child>,
    gone: bool,
}

#[derive(Clone)]
pub struct Launch {
    pub folder: PathBuf,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mode: Option<String>,
    pub resume: Option<String>,
    pub fork: bool,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub modes: crate::modes::Modes,
    pub standards: String,
    pub login: String,
}

impl Launch {
    pub fn id(&self) -> String {
        self.resume.clone().filter(|_| !self.fork).unwrap_or_else(uuid)
    }
}

pub struct Driver {
    pub window: u64,
    pub tree: bool,
    pub id: String,
    proc: Arc<Mutex<Proc>>,
    say: Say,
    stdin: Option<Sender<Value>>,
    acp: Option<Sender<Msg>>,
    requests: u32,
    sent: Vec<String>,
    stderr: Tail,
}

pub fn uuid() -> String {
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

fn keep_tail(err: Option<ChildStderr>, far: Option<PathBuf>, tail: &Tail) -> Receiver<()> {
    let (ended, quiet) = std::sync::mpsc::channel();
    if let Some(err) = err {
        let kept = tail.clone();
        std::thread::spawn(move || {
            let _ended = ended;
            for line in BufReader::new(err).split(b'\n').map_while(Result::ok).map(|l| String::from_utf8_lossy(&l).trim_end().to_string()).filter(|l| !l.trim().is_empty()) {
                if let Some(folder) = &far {
                    crate::remote::refused(folder, &line);
                }
                let mut t = kept.lock().unwrap_or_else(|e| e.into_inner());
                if t.len() == TAIL {
                    t.pop_front();
                }
                t.push_back(line.chars().take(300).collect());
            }
        });
    }
    quiet
}

fn held(proc: &Mutex<Proc>) -> MutexGuard<'_, Proc> {
    proc.lock().unwrap_or_else(|e| e.into_inner())
}

fn end(mut child: Child, tree: bool) {
    if cfg!(windows) && tree {
        // the tree is found through the first process, so that one must still be there
        let _ = hidden(Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()])).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn begin(say: Say, tree: bool, run: impl FnOnce(Say) -> io::Result<Begun> + Send + 'static) -> Arc<Mutex<Proc>> {
    let proc = Arc::new(Mutex::new(Proc::default()));
    let own = proc.clone();
    std::thread::spawn(move || {
        if held(&own).gone {
            return;
        }
        let (guard, out) = (own.clone(), say.clone());
        let begun = run(Arc::new(move |line| {
            if !held(&guard).gone {
                out(line);
            }
        }));
        let mut p = held(&own);
        match begun {
            Ok((child, _)) if p.gone => {
                drop(p);
                end(child, tree);
            }
            Ok((child, read)) => {
                p.child = Some(child);
                drop(p);
                say(Some(json!({"type": STARTED})));
                read();
            }
            Err(e) if !p.gone => {
                p.gone = true;
                drop(p);
                say(Some(json!({"type": FAILED, "missing": e.kind() == io::ErrorKind::NotFound, "said": e.to_string()})));
            }
            Err(_) => {}
        }
    });
    proc
}

fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(cmd, 0x0800_0000); // CREATE_NO_WINDOW: the release build has no console to share
    cmd
}

pub fn verdict(permission: &Permission, allow: bool, input: Option<Value>) -> Value {
    if allow {
        json!({"behavior": "allow", "updatedInput": input.unwrap_or_else(|| permission.input.clone())})
    } else {
        json!({"behavior": "deny", "message": "Denied in Nova."})
    }
}

/// Asks a claude that gets no prompt, so it costs no tokens, for its slash commands, and returns its session id.
/// Hooks are off and nothing is saved, so plugins and transcripts never see it; `on_line` gets the answer or None.
pub fn probe(folder: PathBuf, on_line: impl Fn(&str, Option<Value>) + Send + 'static) -> String {
    let id = uuid();
    let session = id.clone();
    std::thread::spawn(move || on_line(&session, fresh(Some(&folder), &[], &session, &[json!({"subtype": "initialize"})])));
    id
}

/// Sends `requests` one by one to a claude like the probe's, blocking until the last is answered; for a worker thread.
pub fn fresh(folder: Option<&std::path::Path>, env: &[(String, String)], session: &str, requests: &[Value]) -> Option<Value> {
    let argv = ["claude", "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-hook-events", "--session-id", session, "--no-session-persistence", "--settings", r#"{"disableAllHooks":true}"#];
    let mut cmd = crate::remote::command(folder.unwrap_or(std::path::Path::new("")), &argv, env);
    let far = folder.filter(|f| crate::remote::split(f).is_some()).map(std::path::Path::to_path_buf);
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(if far.is_some() { Stdio::piped() } else { Stdio::null() }).spawn().ok()?;
    if let (Some(folder), Some(err)) = (far, child.stderr.take()) {
        std::thread::spawn(move || crate::remote::refused(&folder, &io::read_to_string(err).unwrap_or_default()));
    }
    // shortcut: no timeout, a claude that never answers keeps this thread until Nova exits and its job object ends it
    let (mut stdin, out) = (child.stdin.take()?, child.stdout.take()?);
    let mut lines = BufReader::new(out).lines().map_while(Result::ok);
    let mut answer = None;
    for (i, request) in requests.iter().enumerate() {
        let sent = writeln!(stdin, "{}", json!({"type": "control_request", "request_id": format!("nova-probe-{i}"), "request": request}));
        answer = sent.ok().and_then(|()| lines.by_ref().filter_map(|l| serde_json::from_str::<Value>(&l).ok()).find(|v| v["type"] == "control_response"));
        if answer.is_none() {
            break;
        }
    }
    drop(stdin);
    // a request that changes settings is saved after its reply, so give claude time to end on its own before it is killed
    for _ in 0..if requests.len() > 1 { 100 } else { 0 } {
        if child.try_wait().is_ok_and(|s| s.is_some()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    answer
}

fn send_now(sent: &[String], uuid: &str) -> Option<Value> {
    (!uuid.is_empty() && !sent.iter().any(|s| s == uuid)).then(|| json!({"subtype": "interrupt", "send_now": true, "message_uuid": uuid}))
}

fn other(id: &str, launch: &Launch, talk: (Sender<Msg>, Receiver<Msg>), tail: &Tail, say: Say) -> io::Result<Begun> {
    let (p, model) = launch.model.as_deref().and_then(acp::provider).expect("another provider's model");
    let mode = launch.mode.as_deref().unwrap_or_default();
    let thoughts = launch.args.iter().any(|a| a == "--thinking-display");
    let mcp = crate::calls::acp_servers(&launch.args);
    let early = super::compact::early(&launch.args, &launch.folder, &launch.env);
    let login = crate::accounts::split(&launch.login).1;
    login.iter().for_each(|n| crate::accounts::carry(n));
    let mut child = acp::spawn(p, id, &launch.folder, (model, mode, thoughts), (launch.modes, launch.standards.clone()), launch.resume.as_deref(), mcp, early, crate::accounts::env(login), talk, move |_, line| say(line))?;
    keep_tail(child.stderr.take(), None, tail);
    Ok((child, Box::new(|| ())))
}

fn claude(id: &str, launch: &Launch, mut args: Vec<String>, lines: Receiver<Value>, tail: Tail, say: Say) -> io::Result<Begun> {
    let in_place = launch.resume.is_some() && !launch.fork;
    let local = launch.model.as_deref().and_then(|m| crate::local::ready(m, &launch.folder, &launch.env)).transpose()?;
    let model = local.as_ref().map(|l| l.0.clone()).or_else(|| launch.model.clone());
    let mode = launch.mode.clone().map(|m| if local.is_some() && m == "auto" { "manual".into() } else { m });
    let mut argv: Vec<&str> = vec!["claude", "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-hook-events", "--include-partial-messages"];
    argv.extend(["--permission-prompts", "host", "--permission-prompt-tool", "stdio"]);
    if !in_place {
        argv.extend(["--session-id", id]);
    }
    for (flag, value) in [("--model", &model), ("--effort", &launch.effort), ("--permission-mode", &mode)] {
        if let Some(value) = value {
            argv.extend([flag, value]);
        }
    }
    if local.is_some() {
        crate::local::args(&mut args);
    }
    argv.extend(args.iter().map(String::as_str));
    if let Some(from) = &launch.resume {
        argv.extend(["--resume", from]);
        if launch.fork {
            argv.push("--fork-session");
        }
    }
    let env = checkpoints(local.as_ref().map_or(&launch.env, |l| &l.1).clone());
    let far = crate::remote::split(&launch.folder).is_some();
    let mut cmd = crate::remote::command(&launch.folder, &argv, &env);
    if local.is_some() {
        crate::local::clear(&mut cmd, &env);
    }
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    crate::platform::limited(&child);
    if let Some(model) = launch.model.as_deref().filter(|_| local.is_some()) {
        crate::local::chose(id, model);
    }
    let stdout = child.stdout.take().expect("piped stdout");
    let mut pipe = child.stdin.take().expect("piped stdin");
    let quiet = keep_tail(child.stderr.take(), far.then(|| launch.folder.clone()), &tail);
    let read = move || {
        std::thread::spawn(move || lines.iter().try_for_each(|line| pipe.write_all(format!("{}\n", super::attach::expand(line)).as_bytes()).and_then(|()| pipe.flush())));
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(value) = serde_json::from_str(&line) {
                say(Some(value));
            }
        }
        _ = quiet.recv_timeout(std::time::Duration::from_millis(200));
        if far {
            let last = tail.lock().unwrap_or_else(|e| e.into_inner()).back().cloned().unwrap_or_default();
            say(Some(json!({"type": "nova_remote_lost", "said": last})));
        }
        say(None);
    };
    Ok((child, Box::new(read)))
}

impl Driver {
    pub fn spawn(id: String, launch: &Launch, before: impl FnOnce() + Send + 'static, on_line: impl Fn(&str, Option<Value>) + Send + 'static) -> Driver {
        let (on_line, named) = (Mutex::new(on_line), id.clone());
        let say: Say = Arc::new(move |line| on_line.lock().unwrap_or_else(|e| e.into_inner())(&named, line));
        let (launch, stderr, own) = (launch.clone(), Tail::default(), id.clone());
        let tail = stderr.clone();
        if launch.model.as_deref().and_then(acp::provider).is_some() {
            let (tx, rx) = std::sync::mpsc::channel();
            let agent = tx.clone();
            let proc = begin(say.clone(), true, move |say| {
                crate::joint::tree::grow(&launch.folder)?;
                before();
                other(&own, &launch, (agent, rx), &tail, say)
            });
            return Driver { id, proc, say, stdin: None, acp: Some(tx), requests: 0, sent: Vec::new(), stderr, window: 0, tree: true };
        }
        let mut args = crate::remote::trim_args(&launch.folder, &launch.args);
        let servers = crate::calls::take_servers(&mut args);
        let window = launch.model.as_deref().filter(|m| crate::local::is(m)).map_or(0, crate::local::window);
        let (stdin, lines) = std::sync::mpsc::channel::<Value>();
        let proc = begin(say.clone(), false, move |say| {
            before();
            claude(&own, &launch, args, lines, tail, say)
        });
        let mut driver = Driver { id, proc, say, stdin: Some(stdin), acp: None, requests: 0, sent: Vec::new(), stderr, window, tree: false };
        _ = driver.control(json!({"subtype": "initialize"}));
        if let Some(servers) = servers {
            _ = driver.control(json!({"subtype": "mcp_set_servers", "servers": servers}));
        }
        driver
    }

    pub fn stderr(&self) -> Vec<String> {
        self.stderr.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
    }

    fn send(&mut self, line: Value) -> io::Result<()> {
        match (&self.acp, &mut self.stdin) {
            (Some(acp), _) => acp.send(Msg::Nova(line)).map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "the agent has exited")),
            (None, Some(stdin)) => stdin.send(line).map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "the agent has exited")),
            (None, None) => Ok(()),
        }
    }

    fn control(&mut self, request: Value) -> io::Result<()> {
        self.ask(request).map(drop)
    }

    pub fn pid(&self) -> Option<u32> {
        held(&self.proc).child.as_ref().map(Child::id)
    }

    pub fn ask(&mut self, request: Value) -> io::Result<String> {
        self.requests += 1;
        let request_id = format!("nova-{}", self.requests);
        self.send(json!({"type": "control_request", "request_id": request_id, "request": request}))?;
        Ok(request_id)
    }

    /// Sends a message under a uuid of our own, which the transcript keeps, so it can be rewound to; returns that uuid.
    pub fn prompt(&mut self, text: &str) -> io::Result<String> {
        let id = uuid();
        self.send(json!({"type": "user", "message": {"role": "user", "content": text}, "uuid": id, "parent_tool_use_id": null, "session_id": ""}))?;
        self.sent.push(id.clone());
        Ok(id)
    }

    pub fn steer(&mut self, uuid: &str) -> io::Result<()> {
        match send_now(&self.sent, uuid) {
            Some(request) if self.stdin.is_some() => self.control(request),
            _ => Ok(()),
        }
    }

    /// Returns the request id: the CLI answers an error and keeps its model when the plan cannot use the new one.
    pub fn set_model(&mut self, model: &str) -> io::Result<String> {
        self.ask(json!({"subtype": "set_model", "model": model}))
    }

    pub fn set_mode(&mut self, mode: &str) -> io::Result<()> {
        self.control(json!({"subtype": "set_permission_mode", "mode": mode}))
    }

    pub fn set_effort(&mut self, level: &str) -> io::Result<()> {
        self.control(json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": level}}))
    }

    pub fn set_ultracode(&mut self, on: bool) -> io::Result<()> {
        self.control(json!({"subtype": "apply_flag_settings", "settings": {"ultracode": on}}))
    }

    pub fn usage(&mut self) -> io::Result<()> {
        self.control(json!({"subtype": "get_usage", "skip_behaviors": true, "detached": true}))
    }

    pub fn remote(&mut self, on: bool, name: &str) -> io::Result<String> {
        self.ask(json!({"subtype": "remote_control", "enabled": on, "name": name}))
    }

    pub fn interrupt(&mut self) -> io::Result<()> {
        self.control(json!({"subtype": "interrupt"}))
    }

    pub fn answer(&mut self, permission: &Permission, allow: bool, input: Option<Value>) -> io::Result<()> {
        self.respond(&permission.request_id, verdict(permission, allow, input))
    }

    pub fn respond(&mut self, request_id: &str, response: Value) -> io::Result<()> {
        let body = json!({"subtype": "success", "request_id": request_id, "response": response});
        self.send(json!({"type": "control_response", "response": body}))
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        let mut p = held(&self.proc);
        if let Some(child) = p.child.take() {
            drop(p);
            let tree = self.tree;
            match tree {
                true => _ = std::thread::spawn(move || end(child, tree)),
                false => end(child, tree),
            }
        } else if !std::mem::replace(&mut p.gone, true) {
            drop(p);
            (self.say)(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    const SOON: Duration = Duration::from_secs(20);

    fn sleeper() -> Child {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", "agents::driver::tests::sleeps", "--ignored", "--nocapture"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        hidden(&mut cmd).spawn().unwrap()
    }

    #[test]
    #[ignore]
    fn sleeps() {
        std::thread::sleep(Duration::from_secs(60));
    }

    fn driver(run: impl FnOnce(Say, Receiver<Value>) -> io::Result<Begun> + Send + 'static) -> (Driver, Receiver<Option<Value>>) {
        let ((tx, heard), (stdin, lines)) = (channel(), channel());
        let tx = Mutex::new(tx);
        let say: Say = Arc::new(move |line| _ = tx.lock().unwrap().send(line));
        let proc = begin(say.clone(), false, move |say| run(say, lines));
        (Driver { id: "a".into(), proc, say, stdin: Some(stdin), acp: None, requests: 0, sent: Vec::new(), stderr: Tail::default(), window: 0, tree: false }, heard)
    }

    #[test]
    fn what_is_sent_before_the_process_exists_reaches_it_in_order() {
        let ((go, wait), (got, seen)) = (channel::<()>(), channel());
        let (mut d, heard) = driver(move |_, lines| {
            _ = wait.recv();
            Ok((sleeper(), Box::new(move || lines.iter().for_each(|l| _ = got.send(l)))))
        });
        let prompt = d.prompt("first").unwrap();
        d.set_mode("plan").unwrap();
        d.set_model("opus").unwrap();
        d.interrupt().unwrap();
        assert!(d.pid().is_none() && seen.try_recv().is_err() && d.sent == [prompt]);
        go.send(()).unwrap();
        assert_eq!(heard.recv_timeout(SOON).unwrap().unwrap()["type"], STARTED);
        let got: Vec<Value> = (0..4).map(|_| seen.recv_timeout(SOON).unwrap()).collect();
        assert_eq!(got[0]["message"]["content"], "first");
        assert_eq!(got[1..].iter().map(|l| l["request"]["subtype"].as_str().unwrap()).collect::<Vec<_>>(), ["set_permission_mode", "set_model", "interrupt"]);
        assert!(d.pid().is_some());
    }

    #[test]
    fn a_chat_removed_before_its_process_exists_ends_once_and_leaves_no_process() {
        let ((go, wait), (out, pipe), (at, begun)) = (channel::<()>(), channel(), channel());
        let (d, heard) = driver(move |say, _| {
            at.send(()).unwrap();
            _ = wait.recv();
            let mut child = sleeper();
            out.send(child.stdout.take().unwrap()).unwrap();
            say(Some(json!({"type": "result"})));
            Ok((child, Box::new(move || say(None))))
        });
        begun.recv_timeout(SOON).unwrap();
        drop(d);
        assert_eq!(heard.recv_timeout(SOON).unwrap(), None, "the chat ends at once");
        let since = Instant::now();
        go.send(()).unwrap();
        _ = io::read_to_string(pipe.recv_timeout(SOON).unwrap());
        assert!(since.elapsed() < Duration::from_secs(40), "the late process is killed");
        assert!(heard.recv_timeout(SOON).is_err(), "and says nothing more");
    }

    #[test]
    fn a_failed_start_is_told_once_after_the_caller_has_its_id() {
        let launch = |model: &str, resume: Option<&str>, fork| Launch { folder: std::env::temp_dir().join("nova-no-such-folder"), model: Some(model.into()), effort: None, mode: None, resume: resume.map(Into::into), fork, args: Vec::new(), env: Vec::new(), modes: Default::default(), standards: String::new(), login: String::new() };
        assert_eq!(launch("opus", Some("old"), false).id(), "old");
        assert!(launch("opus", Some("old"), true).id() != "old" && launch("opus", None, false).id().len() == 36);
        for model in ["opus", "codex:gpt"] {
            let ((tx, heard), (ran, before)) = (channel(), channel());
            let mut d = Driver::spawn("new".into(), &launch(model, None, false), move || ran.send(()).unwrap(), move |id, line| _ = tx.send((id.to_string(), line)));
            assert_eq!(d.id, "new");
            assert!(d.prompt("hello").is_ok() || before.recv_timeout(SOON).is_ok());
            let (id, line) = heard.recv_timeout(SOON).unwrap();
            let line = line.expect("a failure, not an exit");
            assert!(id == "new" && line["type"] == FAILED && !line["said"].as_str().unwrap().is_empty(), "{line}");
            drop(d);
            assert!(heard.recv_timeout(SOON).is_err(), "nothing follows a failure");
        }
    }

    #[test]
    fn session_ids_are_distinct_v4_uuids() {
        let (a, b) = (super::uuid(), super::uuid());
        assert_ne!(a, b);
        let parts: Vec<_> = a.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
        assert!(a[14..].starts_with('4') && matches!(&a[19..20], "8" | "9" | "a" | "b"));
    }

    #[test]
    fn only_a_prompt_nova_did_not_send_is_sent_now() {
        let sent = ["mine".to_string()];
        assert_eq!(super::send_now(&sent, "mine"), None, "Nova's own prompt is taken in at the next tool call");
        assert_eq!(super::send_now(&sent, ""), None);
        let request = super::send_now(&sent, "phone").expect("a prompt from the Claude app");
        assert_eq!(request, serde_json::json!({"subtype": "interrupt", "send_now": true, "message_uuid": "phone"}), "never a plain interrupt, which would stop the turn");
    }
}
