use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use vte::{Params, Perform};

const SCROLLBACK: usize = 3000;
const SCRIPT: &str = "NOVA_RUN";
const LOGIN: &str = "exec \"${SHELL:-sh}\" -l -i -c \"$0\"";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub ch: char,
    pub fg: Option<[u8; 3]>,
    pub bg: Option<[u8; 3]>,
    pub bold: bool,
    pub faint: bool,
    pub inverse: bool,
}

const BLANK: Cell = Cell { ch: ' ', fg: None, bg: None, bold: false, faint: false, inverse: false };

pub const PALETTE: [[u8; 3]; 16] = [
    [120, 124, 134], [255, 110, 98], [140, 214, 160], [255, 184, 77], [130, 175, 255], [205, 160, 245], [140, 205, 235], [214, 218, 226],
    [150, 154, 164], [255, 140, 128], [170, 232, 186], [255, 208, 130], [170, 210, 255], [222, 190, 255], [175, 225, 245], [236, 238, 244],
];

#[cfg(windows)]
const THEME: &str = "& { try { $e = [char]27; $c = { param($n) $e + '[' + $n + 'm' }; Set-PSReadLineOption -Colors @{ Command = (& $c 93); Keyword = (& $c 95); Member = (& $c 96); Number = (& $c 35); Operator = (& $c 90); Parameter = (& $c 36); String = (& $c 32); Type = (& $c 33); Variable = (& $c 92); Comment = (& $c 90); Default = (& $c 39); Selection = (& $c 7) } } catch {}; if ((Get-Command prompt).Definition -like '*SessionState.Path.CurrentLocation*') { function global:prompt { $e = [char]27; 'PS ' + $e + '[94m' + $ExecutionContext.SessionState.Path.CurrentLocation + $e + '[39m' + ('>' * ($NestedPromptLevel + 1)) + ' ' } } }";

fn color256(n: u16) -> [u8; 3] {
    match n {
        0..=15 => PALETTE[n as usize],
        16..=231 => {
            let n = n - 16;
            let level = |v: u16| if v == 0 { 0 } else { (55 + v * 40) as u8 };
            [level(n / 36), level(n / 6 % 6), level(n % 6)]
        }
        _ => [(8 + (n.min(255) - 232) * 10) as u8; 3],
    }
}

pub struct Screen {
    pub cols: usize,
    pub rows: usize,
    pub lines: Vec<Vec<Cell>>,
    pub cursor: (usize, usize),
    pub show_cursor: bool,
    pen: Cell,
    wrap: bool,
}

impl Screen {
    pub fn used(&self) -> usize {
        let inked = |c: &Cell| c.ch != ' ' || c.bg.is_some() || c.inverse;
        self.lines.iter().rposition(|l| l.iter().any(inked)).map_or(0, |i| i + 1)
    }

    pub fn new(cols: usize, rows: usize) -> Self {
        Screen { cols, rows, lines: vec![Vec::new(); rows], cursor: (0, 0), show_cursor: true, pen: BLANK, wrap: false }
    }

    pub fn top(&self) -> usize {
        self.lines.len() - self.rows
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        while self.lines.len() < rows {
            self.lines.push(Vec::new());
        }
        (self.cols, self.rows) = (cols.max(1), rows.max(1));
        self.cursor = (self.cursor.0.min(self.rows - 1), self.cursor.1.min(self.cols - 1));
    }

    fn line(&mut self, row: usize) -> &mut Vec<Cell> {
        let at = self.top() + row.min(self.rows - 1);
        &mut self.lines[at]
    }

    fn feed(&mut self) {
        if self.cursor.0 + 1 < self.rows {
            self.cursor.0 += 1;
        } else {
            self.lines.push(Vec::new());
            let extra = self.lines.len().saturating_sub(self.rows + SCROLLBACK);
            self.lines.drain(..extra);
        }
    }

    fn erase(&mut self, row: usize, from: usize, to: usize) {
        let line = self.line(row);
        if to >= line.len() {
            line.truncate(from);
        } else {
            line[from.min(to)..to].fill(BLANK);
        }
    }

    fn sgr(&mut self, values: &[u16]) {
        let mut i = 0;
        while i < values.len() {
            match values[i] {
                0 => self.pen = BLANK,
                1 => self.pen.bold = true,
                2 => self.pen.faint = true,
                22 => (self.pen.bold, self.pen.faint) = (false, false),
                7 => self.pen.inverse = true,
                27 => self.pen.inverse = false,
                n @ 30..=37 => self.pen.fg = Some(PALETTE[(n - 30) as usize]),
                n @ 90..=97 => self.pen.fg = Some(PALETTE[(n - 82) as usize]),
                39 => self.pen.fg = None,
                n @ 40..=47 => self.pen.bg = Some(PALETTE[(n - 40) as usize]),
                n @ 100..=107 => self.pen.bg = Some(PALETTE[(n - 92) as usize]),
                49 => self.pen.bg = None,
                code @ (38 | 48) => {
                    let color = match values.get(i + 1) {
                        Some(5) => values.get(i + 2).map(|&n| (color256(n), 3)),
                        Some(2) => values.get(i + 2..i + 5).map(|c| ([c[0] as u8, c[1] as u8, c[2] as u8], 5)),
                        _ => None,
                    };
                    if let Some((c, used)) = color {
                        *(if code == 38 { &mut self.pen.fg } else { &mut self.pen.bg }) = Some(c);
                        i += used - 1;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

impl Perform for Screen {
    fn print(&mut self, ch: char) {
        if self.wrap {
            self.wrap = false;
            self.cursor.1 = 0;
            self.feed();
        }
        let (col, pen) = (self.cursor.1, self.pen);
        let line = self.line(self.cursor.0);
        if line.len() <= col {
            line.resize(col + 1, BLANK);
        }
        line[col] = Cell { ch, ..pen };
        if col + 1 >= self.cols {
            self.wrap = true;
        } else {
            self.cursor.1 += 1;
        }
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            b'\n' | 0x0b | 0x0c => self.feed(),
            b'\r' => self.cursor.1 = 0,
            0x08 => self.cursor.1 = self.cursor.1.saturating_sub(1),
            b'\t' => self.cursor.1 = ((self.cursor.1 / 8 + 1) * 8).min(self.cols - 1),
            _ => return,
        }
        self.wrap = false;
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        let values: Vec<u16> = params.iter().flatten().copied().collect();
        let n = |i: usize| values.get(i).copied().filter(|&v| v != 0).unwrap_or(1) as usize;
        let first = values.first().copied().unwrap_or(0);
        let (row, col) = self.cursor;
        let (rows, cols) = (self.rows, self.cols);
        if intermediates.first() == Some(&b'?') {
            match (action, first) {
                ('h' | 'l', 25) => self.show_cursor = action == 'h',
                ('h' | 'l', 47 | 1047 | 1049) => {
                    for r in 0..rows {
                        self.line(r).clear();
                    }
                }
                _ => {}
            }
            return;
        }
        self.wrap = false;
        match action {
            'A' => self.cursor.0 = row.saturating_sub(n(0)),
            'B' => self.cursor.0 = (row + n(0)).min(rows - 1),
            'C' => self.cursor.1 = (col + n(0)).min(cols - 1),
            'D' => self.cursor.1 = col.saturating_sub(n(0)),
            'E' => self.cursor = ((row + n(0)).min(rows - 1), 0),
            'F' => self.cursor = (row.saturating_sub(n(0)), 0),
            'G' | '`' => self.cursor.1 = (n(0) - 1).min(cols - 1),
            'd' => self.cursor.0 = (n(0) - 1).min(rows - 1),
            'H' | 'f' => self.cursor = ((n(0) - 1).min(rows - 1), (n(1) - 1).min(cols - 1)),
            'J' => {
                let span = match first {
                    0 => (row + 1)..rows,
                    1 => 0..row,
                    _ => 0..rows,
                };
                match first {
                    0 => self.erase(row, col, usize::MAX),
                    1 => self.erase(row, 0, col + 1),
                    _ => {}
                }
                for r in span {
                    self.line(r).clear();
                }
                if first == 3 {
                    let top = self.top();
                    self.lines.drain(..top);
                }
            }
            'K' => match first {
                0 => self.erase(row, col, usize::MAX),
                1 => self.erase(row, 0, col + 1),
                _ => self.line(row).clear(),
            },
            'X' => self.erase(row, col, col + n(0)),
            'P' => {
                let line = self.line(row);
                if col < line.len() {
                    line.drain(col..(col + n(0)).min(line.len()));
                }
            }
            '@' => {
                let line = self.line(row);
                if col < line.len() {
                    line.splice(col..col, std::iter::repeat_n(BLANK, n(0)));
                    line.truncate(cols);
                }
            }
            'L' | 'M' | 'S' | 'T' => {
                let (top, at) = (self.top(), if matches!(action, 'L' | 'M') { row } else { 0 });
                for _ in 0..n(0).min(rows - at) {
                    if matches!(action, 'L' | 'T') {
                        self.lines.remove(top + rows - 1);
                        self.lines.insert(top + at, Vec::new());
                    } else {
                        self.lines.remove(top + at);
                        self.lines.insert(top + rows - 1, Vec::new());
                    }
                }
            }
            'm' => self.sgr(if values.is_empty() { &[0] } else { &values }),
            _ => {}
        }
    }
}

pub struct Term {
    pub screen: Arc<Mutex<Screen>>,
    input: File,
    #[cfg(windows)]
    pty: windows_sys::Win32::System::Console::HPCON,
    #[cfg(windows)]
    process: windows_sys::Win32::Foundation::HANDLE,
    #[cfg(unix)]
    child: Mutex<std::process::Child>,
}

#[cfg(windows)]
pub const SHELLS: [(&str, &str); 5] = [("Windows PowerShell", "powershell"), ("PowerShell 7", "pwsh"), ("Command Prompt", "cmd"), ("Git Bash", "bash"), ("WSL", "wsl")];

#[cfg(unix)]
pub const SHELLS: [(&str, &str); 4] = [("Login shell ($SHELL)", "login"), ("bash", "bash"), ("zsh", "zsh"), ("fish", "fish")];

fn found(has: impl Fn(&str) -> bool) -> Vec<(&'static str, &'static str)> {
    SHELLS.iter().copied().filter(|s| has(s.1)).collect()
}

pub fn shells() -> &'static [(&'static str, &'static str)] {
    static FOUND: std::sync::OnceLock<Vec<(&str, &str)>> = std::sync::OnceLock::new();
    FOUND.get_or_init(|| found(installed))
}

fn pick(saved: &str, list: &[(&'static str, &'static str)]) -> &'static str {
    list.iter().find(|s| s.1 == saved).or_else(|| list.iter().find(|s| s.1 == "pwsh")).or(list.first()).map_or(SHELLS[0].1, |s| s.1)
}

pub fn chosen(saved: &str) -> &'static str {
    pick(saved, shells())
}

#[cfg(windows)]
fn git_bash() -> Option<std::path::PathBuf> {
    let beside_git = crate::agents::acp::find("git").and_then(|g| Some(g.parent()?.parent()?.join("bin").join("bash.exe")));
    let installed = std::env::var_os("ProgramFiles").map(|d| std::path::PathBuf::from(d).join("Git").join("bin").join("bash.exe"));
    beside_git.into_iter().chain(installed).find(|p| p.is_file())
}

#[cfg(windows)]
fn installed(id: &str) -> bool {
    match id {
        "pwsh" => crate::agents::acp::find("pwsh").is_some(),
        "bash" => git_bash().is_some(),
        "wsl" => crate::platform::wsl_installed(),
        _ => true,
    }
}

#[cfg(unix)]
fn installed(id: &str) -> bool {
    let login = std::env::var("SHELL").ok().and_then(|s| Some(Path::new(&s).file_name()?.to_string_lossy().into_owned()));
    id == "login" || (login.as_deref() != Some(id) && crate::agents::acp::find(id).is_some())
}

#[cfg(windows)]
fn command(id: &str, bash: Option<&Path>) -> (String, Vec<(String, String)>) {
    match (id, bash) {
        ("pwsh", _) => (format!("pwsh.exe -NoLogo -NoExit -Command \"{THEME}\""), Vec::new()),
        ("cmd", _) => ("cmd.exe".into(), vec![("PROMPT".into(), std::env::var("PROMPT").ok().filter(|p| p != "$P$G").unwrap_or("$E[94m$P$E[39m$G".into()))]),
        ("bash", Some(bash)) => (format!("\"{}\" --login -i", bash.display()), vec![("CHERE_INVOKING".into(), "1".into())]),
        ("wsl", _) => ("wsl.exe".into(), Vec::new()),
        _ => (format!("powershell.exe -NoLogo -NoExit -Command \"{THEME}\""), Vec::new()),
    }
}

#[cfg(unix)]
fn command(id: &str, _: Option<&Path>) -> (String, Vec<(String, String)>) {
    match SHELLS.iter().find(|s| s.1 == id && id != "login") {
        Some(s) => (format!("exec {} -l", s.1), Vec::new()),
        None => ("exec \"${SHELL:-/bin/sh}\" -l".into(), Vec::new()),
    }
}

fn shell(saved: &str) -> (String, Vec<(String, String)>) {
    let id = chosen(saved);
    #[cfg(windows)]
    let bash = if id == "bash" { git_bash() } else { None };
    #[cfg(unix)]
    let bash: Option<std::path::PathBuf> = None;
    command(id, bash.as_deref())
}

#[cfg(windows)]
fn once(id: &str, bash: Option<&Path>, script: &str) -> (String, Vec<(String, String)>) {
    let env = vec![(SCRIPT.to_string(), script.to_string())];
    let power = |exe: &str| format!("{exe} -NoLogo -Command \"Invoke-Expression ($env:{SCRIPT} + [char]10 + '$novaOk = $?'); if ($novaOk) {{ exit 0 }}; if ($LASTEXITCODE) {{ exit $LASTEXITCODE }}; exit 1\"");
    match (id, bash) {
        ("pwsh", _) => (power("pwsh.exe"), env),
        ("cmd", _) => (format!("cmd.exe /s /c \"{}\"", script.lines().collect::<Vec<_>>().join(" & ")), Vec::new()),
        ("bash", Some(bash)) => (format!("\"{}\" --login -i -c \"eval \\\"$NOVA_RUN\\\"\"", bash.display()), env.into_iter().chain([("CHERE_INVOKING".into(), "1".into())]).collect()),
        ("wsl", _) => (["wsl.exe", "--exec", "sh", "-c", LOGIN, script].map(crate::remote::win_quote).join(" "), Vec::new()),
        _ => (power("powershell.exe"), env),
    }
}

#[cfg(unix)]
fn once(id: &str, _: Option<&Path>, script: &str) -> (String, Vec<(String, String)>) {
    let shell = SHELLS.iter().find(|s| s.1 == id && id != "login").map_or("\"${SHELL:-/bin/sh}\"", |s| s.1);
    (format!("exec {shell} -l -i -c \"$NOVA_RUN\""), vec![(SCRIPT.into(), script.into())])
}

impl Term {
    pub fn once(folder: &Path, cols: usize, rows: usize, saved: &str, script: &str) -> io::Result<Term> {
        if let Some((line, env)) = crate::remote::shell_line(folder, Some(&["sh", "-c", LOGIN, script])) {
            return Term::run(Path::new(""), cols, rows, &line, &env);
        }
        let id = chosen(saved);
        #[cfg(windows)]
        let bash = if id == "bash" { git_bash() } else { None };
        #[cfg(unix)]
        let bash: Option<std::path::PathBuf> = None;
        let (line, env) = once(id, bash.as_deref(), script);
        Term::run(folder, cols, rows, &line, &env)
    }

    pub fn spawn(folder: &Path, cols: usize, rows: usize, saved: &str) -> io::Result<Term> {
        match crate::remote::shell_line(folder, None) {
            Some((line, env)) => Term::run(Path::new(""), cols, rows, &line, &env),
            None => {
                let (line, env) = shell(saved);
                Term::run(folder, cols, rows, &line, &env)
            }
        }
    }

    pub fn write(&mut self, bytes: &[u8]) {
        _ = self.input.write_all(bytes);
    }

    pub fn text(&self) -> String {
        let s = self.screen.lock().unwrap();
        s.lines.iter().map(|l| l.iter().map(|c| c.ch).collect::<String>().trim_end().to_string()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
    }
}

fn read_into(screen: &Arc<Mutex<Screen>>, mut output: File, env: &[(String, String)]) {
    let (shared, mut refusal) = (screen.clone(), crate::remote::watch_refusal(env));
    std::thread::spawn(move || {
        let (mut parser, mut buf) = (vte::Parser::new(), [0u8; 8192]);
        while let Ok(n) = output.read(&mut buf).map_err(drop).and_then(|n| if n == 0 { Err(()) } else { Ok(n) }) {
            parser.advance(&mut *shared.lock().unwrap(), &buf[..n]);
            if let Some(watch) = refusal.as_mut() {
                watch(&buf[..n]);
            }
        }
    });
}

#[cfg(unix)]
impl Term {
    // the line runs through sh, as a console line does through CreateProcess on Windows
    pub fn run(folder: &Path, cols: usize, rows: usize, line: &str, env: &[(String, String)]) -> io::Result<Term> {
        use std::os::fd::FromRawFd;
        use std::os::unix::process::CommandExt;
        let mut size = libc::winsize { ws_row: rows as u16, ws_col: cols as u16, ws_xpixel: 0, ws_ypixel: 0 };
        let (mut master, mut slave) = (0, 0);
        if unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null_mut::<libc::termios>(), &mut size) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let (master, slave) = unsafe {
            libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(slave, libc::F_SETFD, libc::FD_CLOEXEC);
            (File::from_raw_fd(master), File::from_raw_fd(slave))
        };
        let mut cmd = std::process::Command::new("/bin/sh");
        cmd.arg("-c").arg(line).envs(env.iter().map(|(k, v)| (k, v))).env("TERM", "xterm-256color");
        cmd.stdin(slave.try_clone()?).stdout(slave.try_clone()?).stderr(slave);
        if folder.is_dir() {
            cmd.current_dir(folder);
        }
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = cmd.spawn()?;
        drop(cmd);
        let screen = Arc::new(Mutex::new(Screen::new(cols, rows)));
        read_into(&screen, master.try_clone()?, env);
        Ok(Term { screen, input: master, child: Mutex::new(child) })
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        use std::os::fd::AsRawFd;
        self.screen.lock().unwrap().resize(cols, rows);
        let size = libc::winsize { ws_row: rows as u16, ws_col: cols as u16, ws_xpixel: 0, ws_ypixel: 0 };
        unsafe { libc::ioctl(self.input.as_raw_fd(), libc::TIOCSWINSZ as _, &size as *const libc::winsize) };
    }

    pub fn end(&mut self) {
        if self.alive() {
            unsafe { libc::kill(-(self.child.lock().unwrap().id() as libc::pid_t), libc::SIGKILL) };
        }
    }

    pub fn alive(&self) -> bool {
        self.child.lock().unwrap().try_wait().is_ok_and(|s| s.is_none())
    }

    pub fn exit_code(&self) -> Option<u32> {
        self.child.lock().unwrap().try_wait().ok().flatten().map(|s| s.code().map_or(1, |c| c as u32))
    }

    pub fn busy(&self) -> bool {
        use std::os::fd::AsRawFd;
        let shell = self.child.lock().unwrap().id() as libc::pid_t;
        let front = unsafe { libc::tcgetpgrp(self.input.as_raw_fd()) };
        self.alive() && front > 0 && front != shell
    }
}

#[cfg(unix)]
impl Drop for Term {
    fn drop(&mut self) {
        let Ok(child) = self.child.get_mut() else { return };
        if child.try_wait().is_ok_and(|s| s.is_none()) {
            let pid = child.id() as libc::pid_t;
            unsafe { libc::kill(pid, libc::SIGHUP) };
            std::thread::spawn(move || unsafe { libc::waitpid(pid, std::ptr::null_mut(), 0) });
        }
    }
}

#[cfg(windows)]
impl Term {
    pub fn run(folder: &Path, cols: usize, rows: usize, line: &str, env: &[(String, String)]) -> io::Result<Term> {
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::io::FromRawHandle;
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Console::{COORD, CreatePseudoConsole, ClosePseudoConsole};
        use windows_sys::Win32::System::Pipes::CreatePipe;
        use windows_sys::Win32::System::Threading::*;
        unsafe {
            let (mut in_r, mut in_w, mut out_r, mut out_w) = (null_mut(), null_mut(), null_mut(), null_mut());
            if CreatePipe(&mut in_r, &mut in_w, null(), 0) == 0 {
                return Err(io::Error::last_os_error());
            }
            if CreatePipe(&mut out_r, &mut out_w, null(), 0) == 0 {
                let e = io::Error::last_os_error();
                CloseHandle(in_r);
                CloseHandle(in_w);
                return Err(e);
            }
            let mut pty = 0;
            let made = CreatePseudoConsole(COORD { X: cols as i16, Y: rows as i16 }, in_r, out_w, 0, &mut pty);
            CloseHandle(in_r);
            CloseHandle(out_w);
            let (input, output) = (File::from_raw_handle(in_w), File::from_raw_handle(out_r));
            if made < 0 {
                return Err(io::Error::other(format!("could not create a console ({made:#x})")));
            }
            let mut size = 0;
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size);
            let mut attrs = vec![0u8; size];
            let list = attrs.as_mut_ptr().cast();
            let mut info: STARTUPINFOEXW = std::mem::zeroed();
            info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            info.lpAttributeList = list;
            let mut cmd: Vec<u16> = line.encode_utf16().chain([0]).collect();
            let dir: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
            let kept = std::env::vars_os().filter(|(k, _)| !env.iter().any(|(e, _)| k.eq_ignore_ascii_case(e)));
            let vars: Vec<(std::ffi::OsString, std::ffi::OsString)> = kept.chain(env.iter().map(|(k, v)| (k.into(), v.into()))).collect();
            let block: Vec<u16> = vars.iter().flat_map(|(k, v)| k.encode_wide().chain([b'=' as u16]).chain(v.encode_wide()).chain([0])).chain([0]).collect();
            let (block, flags) = if env.is_empty() { (null(), 0) } else { (block.as_ptr().cast(), CREATE_UNICODE_ENVIRONMENT) };
            let mut proc: PROCESS_INFORMATION = std::mem::zeroed();
            let started = InitializeProcThreadAttributeList(list, 1, 0, &mut size) != 0
                && UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize, pty as *const _, size_of::<isize>(), null_mut(), null()) != 0
                && CreateProcessW(null(), cmd.as_mut_ptr(), null(), null(), 0, EXTENDED_STARTUPINFO_PRESENT | flags, block, if folder.is_dir() { dir.as_ptr() } else { null() }, &info.StartupInfo, &mut proc) != 0;
            let e = io::Error::last_os_error();
            DeleteProcThreadAttributeList(list);
            if !started {
                ClosePseudoConsole(pty);
                return Err(e);
            }
            CloseHandle(proc.hThread);
            let screen = Arc::new(Mutex::new(Screen::new(cols, rows)));
            read_into(&screen, output, env);
            Ok(Term { screen, input, pty, process: proc.hProcess })
        }
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        use windows_sys::Win32::System::Console::{COORD, ResizePseudoConsole};
        self.screen.lock().unwrap().resize(cols, rows);
        if self.pty != 0 {
            unsafe { ResizePseudoConsole(self.pty, COORD { X: cols as i16, Y: rows as i16 }) };
        }
    }

    pub fn end(&mut self) {
        let pty = std::mem::take(&mut self.pty);
        if pty != 0 {
            unsafe { windows_sys::Win32::System::Console::ClosePseudoConsole(pty) };
        }
    }

    pub fn alive(&self) -> bool {
        unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(self.process, 0) != 0 }
    }

    pub fn exit_code(&self) -> Option<u32> {
        let mut code = 0;
        (!self.alive() && unsafe { windows_sys::Win32::System::Threading::GetExitCodeProcess(self.process, &mut code) } != 0).then_some(code)
    }

    pub fn busy(&self) -> bool {
        use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
        if !self.alive() {
            return false;
        }
        unsafe {
            let shell = windows_sys::Win32::System::Threading::GetProcessId(self.process);
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
                return false;
            }
            let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snap, &mut p) != 0;
            let mut child = false;
            while more && !child {
                child = p.th32ParentProcessID == shell;
                more = Process32NextW(snap, &mut p) != 0;
            }
            windows_sys::Win32::Foundation::CloseHandle(snap);
            child
        }
    }
}

#[cfg(windows)]
impl Drop for Term {
    fn drop(&mut self) {
        self.end();
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.process) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &Screen) -> Vec<String> {
        s.lines[s.top()..].iter().map(|l| l.iter().map(|c| c.ch).collect::<String>().trim_end().to_string()).collect()
    }

    #[test]
    fn the_screen_follows_vt_sequences() {
        let mut s = Screen::new(10, 3);
        let mut p = vte::Parser::new();
        p.advance(&mut s, b"PS C:\\> ls\r\n\x1b[32mok\x1b[0m done\r\nabcdefghijkl");
        assert_eq!(text(&s), ["ok done", "abcdefghij", "kl"], "long lines wrap and the top line scrolls away");
        assert_eq!(s.lines[s.top()][0].fg, Some(PALETTE[2]));
        assert_eq!(s.lines[s.top()][3].fg, None);
        p.advance(&mut s, b"\x1b[2;3H\x1b[K\x1b[1;1HX\x1b[3;1H\x1b[2P");
        assert_eq!(text(&s), ["Xk done", "ab", ""]);
        p.advance(&mut s, b"\x1b[7msel\x1b[27m\x1b[2mhint\x1b[0m");
        assert!(s.lines[s.top() + 2][2].inverse && !s.lines[s.top() + 2][5].inverse && s.lines[s.top() + 2][5].faint);
        p.advance(&mut s, b"\x1b[2J\x1b[H$ ");
        assert_eq!(text(&s), ["$", "", ""]);
        assert_eq!(s.cursor, (0, 2));
        assert_eq!(s.lines.len(), 4, "the scrolled line stays in the scrollback");
    }

    #[test]
    fn backgrounds_are_kept_next_to_text_colours() {
        let (mut p, mut s) = (vte::Parser::new(), Screen::new(20, 2));
        p.advance(&mut s, b"\x1b[44;1mdir\x1b[0m \x1b[38;5;1;48;2;1;2;3mx\x1b[49my");
        let line = &s.lines[0];
        assert_eq!((line[0].bg, line[3].bg, line[4].bg, line[4].fg, line[5].bg), (Some(PALETTE[4]), None, Some([1, 2, 3]), Some(PALETTE[1]), None));
    }

    #[test]
    fn only_found_shells_are_offered_and_a_missing_choice_falls_back() {
        let list = found(|id| id != SHELLS[1].1);
        assert_eq!(list.len(), SHELLS.len() - 1);
        assert!(!list.contains(&SHELLS[1]) && list[0] == SHELLS[0]);
        assert_eq!(pick(SHELLS[2].1, &list), SHELLS[2].1);
        assert_eq!(pick("gone", &list), SHELLS[0].1);
        assert_eq!(pick("", &found(|_| true)), if cfg!(windows) { "pwsh" } else { "login" }, "PowerShell 7 stays the default when it is there");
    }

    #[cfg(windows)]
    #[test]
    fn each_windows_shell_has_its_command_line() {
        assert!(command("powershell", None).0.starts_with("powershell.exe -NoLogo -NoExit"));
        assert!(command("pwsh", None).0.starts_with("pwsh.exe -NoLogo -NoExit"));
        assert_eq!(command("cmd", None).0, "cmd.exe");
        assert_eq!(command("wsl", None).0, "wsl.exe");
        let bash = Path::new(r"C:\Program Files\Git\bin\bash.exe");
        assert_eq!(command("bash", Some(bash)), (r#""C:\Program Files\Git\bin\bash.exe" --login -i"#.to_string(), vec![("CHERE_INVOKING".to_string(), "1".to_string())]));
        assert!(command("bash", None).0.starts_with("powershell.exe"), "Git Bash that went away falls back to PowerShell");
    }

    #[cfg(windows)]
    #[test]
    fn a_script_runs_in_each_windows_shell_and_says_how_it_ended() {
        let bash = git_bash();
        let mut cases = vec![("cmd", "echo one\nexit 3", 3), ("powershell", "echo \"one two\"\ncmd /c exit 3", 3), ("powershell", "echo one\necho 'done'", 0), ("powershell", "Get-Item nowhere-at-all", 1)];
        if bash.is_some() {
            cases.extend([("bash", "echo \"one\" 'two'\n(exit 3)", 3), ("bash", "for i in one two; do\necho $i\ndone", 0)]);
        }
        for (id, script, code) in cases {
            let (line, env) = once(id, bash.as_deref(), script);
            let t = Term::run(&std::env::temp_dir(), 80, 14, &line, &env).unwrap();
            let done = (0..600).find_map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(50));
                t.exit_code()
            });
            assert_eq!(done, Some(code), "{id}: {script}: {}", t.text());
            assert!(!script.contains("one") || t.text().contains("one"), "{id}: {}", t.text());
        }
    }

    #[cfg(windows)]
    #[test]
    fn an_ended_terminal_keeps_its_words_and_stops_its_command() {
        let mut t = Term::run(&std::env::temp_dir(), 80, 14, "cmd.exe /s /c \"echo here & %SystemRoot%\\System32\\ping.exe -n 60 127.0.0.1\"", &[]).unwrap();
        let until = |t: &Term, ok: &dyn Fn(&Term) -> bool| (0..400).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            ok(t)
        });
        assert!(until(&t, &|t| t.text().contains("here")));
        t.end();
        assert!(until(&t, &|t| !t.alive()) && t.text().contains("here"));
        let s = t.screen.lock().unwrap();
        assert_eq!(s.used(), s.lines.iter().rposition(|l| l.iter().any(|c| c.ch != ' ')).unwrap() + 1);
    }

    #[cfg(windows)]
    #[test]
    fn a_terminal_is_busy_while_its_shell_runs_a_command() {
        let mut t = Term::run(&std::env::temp_dir(), 80, 24, "cmd.exe /d /k", &[]).unwrap();
        let wait = || std::thread::sleep(std::time::Duration::from_millis(50));
        let prompt = (0..400).any(|_| {
            wait();
            t.text().contains('>')
        });
        assert!(prompt && t.alive() && !t.busy(), "a shell at its prompt is idle");
        t.write(b"%SystemRoot%\\System32\\ping.exe -n 30 127.0.0.1\r");
        let busy = (0..400).any(|_| {
            wait();
            t.busy()
        });
        assert!(busy, "a running command keeps the terminal busy: {}", t.text());
    }

    #[cfg(unix)]
    #[test]
    fn each_unix_shell_runs_as_a_login_shell() {
        assert_eq!(command("login", None).0, "exec \"${SHELL:-/bin/sh}\" -l");
        assert_eq!(command("zsh", None).0, "exec zsh -l");
        assert_eq!(command("; rm", None).0, command("login", None).0);
    }
}
