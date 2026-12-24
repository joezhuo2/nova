use crate::remote::{self, Host, Remote};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const FUNCS: &str = r#"exec 2>/dev/null
p() { [ -n "$2" ] && printf 'nova.%s=%s\n' "$1" "$2"; }
m() { while read -r k v _; do case $k in MemTotal:) p mem "$v";; MemAvailable:) p free "$v";; esac; done < /proc/meminfo; }
u() { read -r t _ < /proc/uptime; p up "${t%%.*}"; }
d() { set -- $(df "$1" "$2" | tail -n 1); p disk "$2"; p room "$4"; }
"#;
const UNIX: &str = r#"p host "$(uname -n)"
if [ "$(uname -s)" = Darwin ]; then
  p os "macOS $(sw_vers -productVersion)"
  p cpu "$(sysctl -n machdep.cpu.brand_string)"
  p cores "$(sysctl -n hw.ncpu)"
  p mem "$(($(sysctl -n hw.memsize) / 1024))"
  b=$(sysctl -n kern.boottime | sed 's/^{ sec = \([0-9]*\).*/\1/')
  [ -n "$b" ] && p up "$(($(date +%s) - b))"
else
  p os "$([ -r /etc/os-release ] && . /etc/os-release; echo "${PRETTY_NAME:-$(uname -sr)}")"
  c=$(sed -n 's/^model name[^:]*: //p' /proc/cpuinfo | head -n 1)
  p cpu "${c:-$(uname -m)}"
  p cores "$(getconf _NPROCESSORS_ONLN)"
  m
  u
fi
d -Pk "$HOME"
if [ "$(uname -s)" = Darwin ]; then
  g=$(system_profiler SPDisplaysDataType | sed -n 's/^ *Chipset Model: //p' | head -n 1)
else
  g=$(PATH="$PATH:/usr/lib/wsl/lib" nvidia-smi --query-gpu=name --format=csv,noheader | head -n 1)
  [ -n "$g" ] || g=$(lspci | sed -n '/VGA\|3D\|Display/s/^.*: //p' | head -n 1)
fi
p gpu "$g"
"#;
const CLAUDE: &str = r#"p claude "$(claude --version | head -n 1)"
p end 1
"#;
const ANDROID: &str = r#"p make "$(getprop ro.product.manufacturer)"
p model "$(getprop ro.product.model)"
p avd "$(getprop ro.boot.qemu.avd_name)"
p os "Android $(getprop ro.build.version.release)"
p patch "$(getprop ro.build.version.security_patch)"
p cpu "$(getprop ro.soc.model)"
p cores "$(grep -c ^processor /proc/cpuinfo)"
m
u
d -k /data
p battery "$(dumpsys battery | sed -n 's/^ *level: //p')"
p charge "$(dumpsys battery | sed -n 's/^ *status: //p')"
"#;
const WINDOWS: &str = r"$ErrorActionPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8
$o=Get-CimInstance Win32_OperatingSystem; $c=@(Get-CimInstance Win32_Processor)[0]; $d=Get-CimInstance Win32_LogicalDisk | Where-Object DeviceID -eq $env:SystemDrive
'nova.host='+$env:COMPUTERNAME
'nova.os='+$o.Caption+' '+$o.Version
'nova.cpu='+$c.Name
'nova.cores='+$env:NUMBER_OF_PROCESSORS
'nova.mem='+$o.TotalVisibleMemorySize
'nova.free='+$o.FreePhysicalMemory
'nova.disk='+[int64]($d.Size/1024)
'nova.room='+[int64]($d.FreeSpace/1024)
'nova.up='+[int64]((Get-Date)-$o.LastBootUpTime).TotalSeconds
'nova.gpu='+((Get-CimInstance Win32_VideoController).Name -join ', ')";
const PORTABLE: &str = r"$ErrorActionPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8
Get-PnpDevice -Class WPD -PresentOnly | ForEach-Object { $_.InstanceId+[char]9+$_.FriendlyName+[char]9+$_.Manufacturer }";
const QUICK: Duration = Duration::from_secs(15);
const REACH: Duration = Duration::from_secs(30);
const START: Duration = Duration::from_secs(90);
const MOST_READ: usize = 256 * 1024;
const MOST_TEXT: usize = 120;
const MOST_FOUND: usize = 40;
const NO_REMOTES: &str = "To see other computers here, add an SSH machine or a WSL distro in Settings > New agents > Remotes";
const NO_PHONES: &str = if cfg!(windows) {
    "No phone found. Connect one by USB and unlock it. Android shows more with adb installed and USB debugging on"
} else if cfg!(target_os = "macos") {
    "No phone found. An iPhone needs Xcode and a tap on Trust; Android needs adb installed and USB debugging on"
} else {
    "No phone found. Connect an Android phone with adb installed and USB debugging on"
};
const NO_SIMULATORS: &str = if cfg!(target_os = "macos") {
    "No simulator found. Install Xcode for the iOS ones, or start an Android emulator with adb installed"
} else {
    "No simulator found. Start an Android emulator with adb installed; iOS simulators need a Mac"
};

pub const KINDS: [&str; 3] = ["Computers", "Phones and tablets", "Simulators and emulators"];
pub const COMPUTER: usize = 0;
pub const PHONE: usize = 1;
pub const SIMULATOR: usize = 2;
const HERE: &str = "here";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub key: String,
    pub kind: usize,
    pub name: String,
    pub system: String,
    pub state: &'static str,
    pub on: bool,
    pub busy: bool,
    pub asleep: bool,
    pub note: String,
    pub facts: Vec<(&'static str, String)>,
}

#[derive(Default)]
pub struct Scan {
    pub devices: Vec<Device>,
    pub none: [&'static str; 3],
    pub left: usize,
}

pub type Hub = Arc<Mutex<Scan>>;

pub fn lock(hub: &Hub) -> MutexGuard<'_, Scan> {
    hub.lock().unwrap_or_else(|e| e.into_inner())
}

struct Said {
    code: Option<i32>,
    out: Vec<u8>,
    err: String,
}

impl Said {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).into_owned()
    }
}

fn run(mut cmd: Command, within: Duration) -> Option<Said> {
    remote::hidden(&mut cmd);
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let (tx, rx) = channel();
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [child.stdout.take().map(|p| Box::new(p) as _), child.stderr.take().map(|p| Box::new(p) as _)];
    for (i, mut pipe) in pipes.into_iter().enumerate().filter_map(|(i, p)| Some((i, p?))) {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            while let Ok(n @ 1..) = pipe.read(&mut buf) {
                if tx.send((i, buf[..n].to_vec())).is_err() {
                    return;
                }
            }
        });
    }
    drop(tx);
    let end = Instant::now() + within;
    let mut said = [Vec::new(), Vec::new()];
    while let Some((i, bytes)) = rx.recv_timeout(end.saturating_duration_since(Instant::now())).ok().filter(|_| Instant::now() < end) {
        if said[i].len() < MOST_READ {
            said[i].extend(bytes);
        }
    }
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                _ = child.kill();
                _ = child.wait();
                break None;
            }
        }
    };
    let [out, err] = said;
    Some(Said { code, out, err: String::from_utf8_lossy(&err).into_owned() })
}

fn command(program: &str, args: &[&str]) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args);
    cmd
}

fn clean(s: &str) -> String {
    let words = s.split_whitespace().map(|w| w.chars().filter(|c| !c.is_control()).collect::<String>()).collect::<Vec<_>>().join(" ");
    words.chars().take(MOST_TEXT).collect()
}

fn read(text: &str) -> HashMap<String, String> {
    let pairs = text.lines().filter_map(|l| l.trim_end().strip_prefix("nova.")?.split_once('='));
    pairs.filter(|(k, _)| k.len() <= 12).map(|(k, v)| (k.to_string(), clean(v))).filter(|(_, v)| !v.is_empty()).take(MOST_FOUND).collect()
}

fn size(kb: u64) -> String {
    match kb as f64 / (1 << 20) as f64 {
        g if g >= 1000.0 => format!("{:.1} TB", g / 1024.0),
        g if g >= 10.0 => format!("{g:.0} GB"),
        g => format!("{g:.1} GB"),
    }
}

fn lasted(secs: u64) -> String {
    match (secs / 86_400, secs / 3600 % 24, secs / 60 % 60) {
        (0, 0, m) => format!("{m} min"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

fn facts(v: &HashMap<String, String>) -> Vec<(&'static str, String)> {
    let get = |k: &str| v.get(k).cloned();
    let num = |k: &str| v.get(k).and_then(|n| n.parse::<u64>().ok()).filter(|&n| n > 0);
    let room = |all: &str, left: &str| num(all).map(|a| num(left).filter(|l| *l <= a).map_or(size(a), |l| format!("{} free of {}", size(l), size(a))));
    let model = get("model").map(|m| get("make").filter(|k| !m.to_lowercase().starts_with(&k.to_lowercase())).map_or(m.clone(), |k| format!("{k} {m}")));
    let cores = num("cores").map(|n| format!("{n} cores"));
    let charge = match v.get("charge").map(String::as_str) {
        Some("2") => ", charging",
        Some("5") => ", full",
        _ => "",
    };
    let all = [
        ("Model", model),
        ("System", get("os").map(|o| get("patch").map_or(o.clone(), |p| format!("{o}, security patch {p}")))),
        ("Processor", Some([get("cpu"), cores].into_iter().flatten().collect::<Vec<_>>().join(", ")).filter(|s| !s.is_empty())),
        ("Memory", room("mem", "free")),
        ("Disk", room("disk", "room")),
        ("Graphics", get("gpu")),
        ("Battery", num("battery").filter(|n| *n <= 100).map(|n| format!("{n}%{charge}"))),
        ("Up for", num("up").map(lasted)),
        ("Claude", get("claude").and_then(|c| crate::setup::version(&c)).or_else(|| v.contains_key("end").then(|| "Not installed".into()))),
    ];
    all.into_iter().filter_map(|(k, v)| Some((k, v?))).collect()
}

fn here(claude: Option<String>) -> Device {
    let cmd = if cfg!(windows) { command("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", WINDOWS]) } else { command("sh", &["-c", &format!("{FUNCS}{UNIX}")]) };
    let v = run(cmd, REACH).map_or_else(HashMap::new, |s| read(&s.text()));
    let mut facts = facts(&v);
    facts.extend(claude.map(|c| ("Claude", c)));
    Device { name: v.get("host").map_or("This computer".into(), |h| format!("{h} (this computer)")), system: v.get("os").cloned().unwrap_or_default(), state: "Online", on: true, facts, ..blank(HERE) }
}

fn blank(key: &str) -> Device {
    Device { key: key.into(), kind: COMPUTER, ..Device::default() }
}

fn waiting(key: String, name: &str) -> Device {
    Device { name: name.into(), state: "Checking…", busy: true, ..blank(&key) }
}

fn key(h: &Host) -> String {
    h.remote.path("~").to_string_lossy().into_owned()
}

fn judged(code: Option<i32>, err: &str, password: bool) -> (&'static str, bool, String) {
    let last = err.lines().rev().map(clean).find(|l| !l.is_empty()).unwrap_or_default();
    if err.contains("Permission denied (") {
        let note = if password { "It needs its password. Start a chat on it and Nova asks for it, then refresh" } else { "It refused your key. Check it, or turn on Ask for a password in Settings > New agents > Remotes" };
        ("Online", true, note.into())
    } else if err.contains("Host key verification failed") {
        ("Online", true, "You have not trusted this machine's key yet. Start a chat on it and Nova shows the key, then refresh".into())
    } else if code.is_none() {
        ("Offline", false, "It did not answer in time".into())
    } else if code == Some(255) {
        ("Offline", false, last)
    } else {
        ("Online", true, "It answered, but Nova could not read its details: that needs a machine with sh".into())
    }
}

fn computer(h: &Host, start: bool) -> Device {
    let mut d = Device { name: h.name.clone(), facts: vec![("Address", h.remote.label())], ..blank(&key(h)) };
    if let Remote::Wsl { distro } = &h.remote {
        let has = |args: &[&str]| run(remote::wsl(args), QUICK).is_some_and(|s| remote::distros(&s.out).iter().any(|x| x.eq_ignore_ascii_case(distro)));
        if !start && !has(&["-l", "--running", "-q"]) {
            d.asleep = has(&["-l", "-q"]);
            (d.state, d.note) = if d.asleep { ("Stopped", "Nova does not start it just to look. Check starts it".into()) } else { ("Not found", "WSL on this computer lists no distro with this name".into()) };
            return d;
        }
    }
    let said = run(remote::quiet(h, &["sh", "-c", &format!("{FUNCS}{UNIX}{CLAUDE}")]), if start { START } else { REACH });
    let v = said.as_ref().map_or_else(HashMap::new, |s| read(&s.text()));
    if let Some(s) = &said {
        remote::refused(&h.remote.path("~"), &s.err);
    }
    if v.contains_key("host") {
        (d.state, d.on, d.system) = ("Online", true, v.get("os").cloned().unwrap_or_default());
        d.facts.extend(facts(&v));
        return d;
    }
    (d.state, d.on, d.note) = match (&h.remote, said) {
        (Remote::Wsl { .. }, _) => ("Offline", false, "WSL could not run a command in this distro".into()),
        (_, None) => ("Offline", false, "Nova could not run ssh on this computer".into()),
        (_, Some(s)) => judged(s.code, &s.err, h.password),
    };
    d
}

struct Listed {
    serial: String,
    state: String,
    model: String,
}

fn adb_list(text: &str) -> Vec<Listed> {
    let serial = |s: &str| !s.is_empty() && s.len() <= 100 && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '_' | '-'));
    let rows = text.lines().skip_while(|l| !l.starts_with("List of devices")).skip(1).filter_map(|l| {
        let mut words = l.split_whitespace();
        let (s, state) = (words.next().filter(|s| serial(s))?, words.next()?);
        let model = words.find_map(|w| w.strip_prefix("model:")).map_or(String::new(), |m| clean(&m.replace('_', " ")));
        Some(Listed { serial: s.into(), state: state.into(), model })
    });
    rows.take(MOST_FOUND).collect()
}

fn android(l: &Listed, v: &HashMap<String, String>) -> Device {
    let kind = if l.serial.starts_with("emulator-") { SIMULATOR } else { PHONE };
    let (state, on, note) = match l.state.as_str() {
        "device" => (if kind == PHONE { "Connected" } else { "Started" }, true, ""),
        "unauthorized" | "authorizing" => ("Locked to adb", false, "Unlock it and allow USB debugging from this computer, then refresh"),
        _ => ("Offline", false, "adb lists it but gets no answer. Reconnect it, then refresh"),
    };
    let name = [v.get("avd").map(|a| a.replace('_', " ")), v.get("model").cloned(), Some(l.model.clone())].into_iter().flatten().find(|n| !n.is_empty()).unwrap_or(l.serial.clone());
    Device { key: format!("adb:{}", l.serial), kind, name, system: v.get("os").cloned().unwrap_or_default(), state, on, note: note.into(), facts: [facts(v), vec![("Serial", l.serial.clone())]].concat(), ..Device::default() }
}

fn portable(text: &str, known: &[Device]) -> Vec<Device> {
    let rows = text.lines().filter_map(|l| {
        let mut parts = l.trim_end().split('\t');
        let id = parts.next().filter(|id| id.to_ascii_uppercase().starts_with("USB\\"))?;
        let (name, maker) = (clean(parts.next().unwrap_or_default()), clean(parts.next().unwrap_or_default()));
        let twin = known.iter().any(|d| d.kind == PHONE && (d.key.strip_prefix("adb:").is_some_and(|s| id.ends_with(s)) || d.name.eq_ignore_ascii_case(&name)));
        let facts = vec![("Maker", maker), ("Connection", "USB".to_string())].into_iter().filter(|f| !f.1.is_empty()).collect();
        (!name.is_empty() && !twin).then(|| Device { key: format!("usb:{}", clean(id)), kind: PHONE, name, state: "Connected", on: true, note: "Windows tells no more about it. For an Android phone, adb with USB debugging on does".into(), facts, ..Device::default() })
    });
    rows.take(MOST_FOUND).collect()
}

fn apple(json: &str) -> Vec<Device> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let rows = v["result"]["devices"].as_array().into_iter().flatten().filter_map(|d| {
        let text = |a: &str, b: &str| d[a][b].as_str().map(clean).filter(|s| !s.is_empty());
        let (hard, soft, link) = ("hardwareProperties", "deviceProperties", "connectionProperties");
        let id = d["identifier"].as_str().map(clean)?;
        let system = text(soft, "osVersionNumber").map(|n| format!("{} {n}", text(hard, "platform").unwrap_or("iOS".into()))).unwrap_or_default();
        let paired = text(link, "pairingState").is_none_or(|s| s == "paired");
        let on = text(link, "tunnelState").is_some_and(|s| s != "unavailable") && text(link, "transportType").is_some();
        let how = text(link, "transportType").map(|t| if t == "wired" { "USB".to_string() } else { "Network".into() });
        let facts = [
            ("Model", text(hard, "marketingName").or(text(hard, "productType"))),
            ("System", Some(system.clone()).filter(|s| !s.is_empty())),
            ("Processor", d[hard]["cpuType"]["name"].as_str().map(clean)),
            ("Disk", d[hard]["internalStorageCapacity"].as_u64().map(|b| size(b / 1024))),
            ("Connection", how),
            ("UDID", text(hard, "udid")),
        ];
        Some(Device {
            key: format!("apple:{id}"),
            kind: PHONE,
            name: text(soft, "name").or(text(hard, "marketingName")).unwrap_or("Apple device".into()),
            system,
            state: if on { "Connected" } else { "Not connected" },
            on,
            note: if paired { String::new() } else { "Unlock it and tap Trust, then refresh".into() },
            facts: facts.into_iter().filter_map(|(k, v)| Some((k, v?))).collect(),
            ..Device::default()
        })
    });
    rows.take(MOST_FOUND).collect()
}

fn apple_devices() -> Vec<Device> {
    if !crate::simulator::ready() {
        return Vec::new();
    }
    let file = std::env::temp_dir().join(format!("nova-devices-{}.json", crate::agents::driver::uuid()));
    _ = run(command("xcrun", &["devicectl", "list", "devices", "--quiet", "--json-output", &file.to_string_lossy()]), REACH);
    let found = std::fs::read_to_string(&file).map(|t| apple(&t)).unwrap_or_default();
    _ = std::fs::remove_file(file);
    found
}

fn simulated(d: crate::simulator::Device) -> Device {
    let on = d.booted();
    Device { key: format!("sim:{}", d.udid), kind: SIMULATOR, name: d.name, facts: vec![("System", d.system.clone()), ("UDID", d.udid)], system: d.system, state: if on { "Started" } else { "Shut down" }, on, ..Device::default() }
}

fn handhelds() -> Vec<Device> {
    let listed = run(command("adb", &["devices", "-l"]), QUICK).map_or_else(Vec::new, |s| adb_list(&s.text()));
    let details = |l: &Listed| run(command("adb", &["-s", &l.serial, "shell", &format!("{FUNCS}{ANDROID}")]), QUICK).map_or_else(HashMap::new, |s| read(&s.text()));
    let mut found: Vec<Device> = listed.iter().map(|l| android(l, &if l.state == "device" { details(l) } else { HashMap::new() })).collect();
    if cfg!(windows) {
        let more = run(command("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", PORTABLE]), REACH).map_or_else(Vec::new, |s| portable(&s.text(), &found));
        found.extend(more);
    }
    found.extend(apple_devices());
    if crate::simulator::ready() {
        found.extend(crate::simulator::listed().unwrap_or_default().into_iter().take(MOST_FOUND).map(simulated));
    }
    found
}

fn put(hub: &Hub, d: Device) {
    let mut s = lock(hub);
    if let Some(old) = s.devices.iter_mut().find(|o| o.key == d.key) {
        *old = d;
    }
    s.left = s.left.saturating_sub(1);
}

pub fn start(hub: &Hub, hosts: &[Host], claude: Option<String>, demo: bool) {
    let mut s = lock(hub);
    if s.left > 0 {
        return;
    }
    if demo || cfg!(test) {
        *s = shown();
        return;
    }
    let old = std::mem::take(&mut s.devices);
    let rows = std::iter::once((HERE.to_string(), "This computer")).chain(hosts.iter().map(|h| (key(h), h.name.as_str())));
    s.devices = rows.map(|(k, name)| old.iter().find(|d| d.key == k).map_or_else(|| waiting(k.clone(), name), |d| Device { busy: true, asleep: false, ..d.clone() })).collect();
    s.devices.extend(old.into_iter().filter(|d| d.kind != COMPUTER));
    s.none[COMPUTER] = if hosts.is_empty() { NO_REMOTES } else { "" };
    s.left = hosts.len() + 2;
    drop(s);
    let at = hub.clone();
    std::thread::spawn(move || put(&at, here(claude)));
    for h in hosts.iter().cloned() {
        let at = hub.clone();
        std::thread::spawn(move || put(&at, computer(&h, false)));
    }
    let at = hub.clone();
    std::thread::spawn(move || {
        let found = handhelds();
        let mut s = lock(&at);
        for (kind, none) in [(PHONE, NO_PHONES), (SIMULATOR, NO_SIMULATORS)] {
            s.none[kind] = if found.iter().any(|d| d.kind == kind) { "" } else { none };
        }
        s.devices.retain(|d| d.kind == COMPUTER);
        s.devices.extend(found);
        s.left = s.left.saturating_sub(1);
    });
}

pub fn wake(hub: &Hub, hosts: &[Host], at: &str) {
    let Some(h) = hosts.iter().find(|h| key(h) == at).cloned() else { return };
    let mut s = lock(hub);
    let Some(d) = s.devices.iter_mut().find(|d| d.key == at && d.asleep) else { return };
    (d.state, d.busy, d.asleep) = ("Starting…", true, false);
    s.left += 1;
    drop(s);
    let hub = hub.clone();
    std::thread::spawn(move || put(&hub, computer(&h, true)));
}

fn shown() -> Scan {
    let of = |key: &str, kind: usize, name: &str, system: &str, state: &'static str, facts: &[(&'static str, &str)]| Device {
        key: key.into(),
        kind,
        name: name.into(),
        system: system.into(),
        state,
        on: matches!(state, "Online" | "Connected" | "Started"),
        facts: facts.iter().map(|(k, v)| (*k, v.to_string())).collect(),
        ..Device::default()
    };
    let devices = vec![
        of(HERE, COMPUTER, "STUDIO (this computer)", "Windows 11 Home", "Online", &[("System", "Windows 11 Home 10.0.26300"), ("Processor", "AMD Ryzen AI 9 HX 370, 24 cores"), ("Memory", "16 GB free of 31 GB"), ("Disk", "86 GB free of 925 GB"), ("Graphics", "AMD Radeon 890M"), ("Up for", "2 d 4 h"), ("Claude", "2.1.337")]),
        of("ssh://dev@devbox.local/~", COMPUTER, "devbox", "Ubuntu 24.04.3 LTS", "Online", &[("Address", "SSH dev@devbox.local"), ("System", "Ubuntu 24.04.3 LTS"), ("Processor", "AMD EPYC 7543P, 32 cores"), ("Memory", "97 GB free of 126 GB"), ("Disk", "1.2 TB free of 1.8 TB"), ("Graphics", "NVIDIA RTX A5000"), ("Up for", "41 d 6 h"), ("Claude", "2.1.336")]),
        Device { note: "It did not answer in time".into(), ..of("ssh://pi@attic.local/~", COMPUTER, "attic", "", "Offline", &[("Address", "SSH pi@attic.local")]) },
        Device { asleep: true, note: "Nova does not start it just to look. Check starts it".into(), ..of("wsl://Debian/~", COMPUTER, "Debian", "", "Stopped", &[("Address", "WSL Debian")]) },
        of("adb:R5CT10ABCDE", PHONE, "Pixel 9", "Android 16", "Connected", &[("Model", "Google Pixel 9"), ("System", "Android 16, security patch 2026-12-05"), ("Processor", "Tensor G4, 8 cores"), ("Memory", "4.9 GB free of 11 GB"), ("Disk", "61 GB free of 109 GB"), ("Battery", "82%, charging"), ("Up for", "3 d 11 h"), ("Serial", "R5CT10ABCDE")]),
        of("adb:emulator-5554", SIMULATOR, "Medium Phone API 36", "Android 16", "Started", &[("System", "Android 16"), ("Memory", "0.9 GB free of 2.0 GB"), ("Serial", "emulator-5554")]),
    ];
    Scan { devices, ..Scan::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact<'a>(d: &'a [(&'static str, String)], k: &str) -> &'a str {
        d.iter().find(|f| f.0 == k).map_or("", |f| &f.1)
    }

    #[test]
    fn a_computer_s_answer_becomes_facts_and_junk_around_it_is_left_out() {
        let text = "Welcome to devbox!\nnova.host=devbox\nnova.os=Ubuntu 24.04.3 LTS\nnova.cpu=AMD EPYC  7543P\nnova.cores=32\nnova.mem=131900000\nnova.free=101000000\nnova.disk=1900000000\nnova.room=1300000000\nnova.up=3564000\nnova.gpu=\u{1b}[31mRTX\nnova.claude=2.1.336 (Claude Code)\nnova.end=1\n";
        let f = facts(&read(text));
        assert_eq!((fact(&f, "System"), fact(&f, "Processor")), ("Ubuntu 24.04.3 LTS", "AMD EPYC 7543P, 32 cores"));
        assert_eq!((fact(&f, "Memory"), fact(&f, "Disk")), ("96 GB free of 126 GB", "1.2 TB free of 1.8 TB"));
        assert_eq!((fact(&f, "Up for"), fact(&f, "Claude"), fact(&f, "Graphics")), ("41 d 6 h", "2.1.336", "[31mRTX"));
        let f = facts(&read("nova.mem=-5\nnova.free=9\nnova.disk=10\nnova.room=99999999999\nnova.up=nan\nnova.end=1\n"));
        assert_eq!((fact(&f, "Memory"), fact(&f, "Disk"), fact(&f, "Up for"), fact(&f, "Claude")), ("", "0.0 GB", "", "Not installed"));
        assert_eq!(read(&format!("nova.os={}", "x".repeat(9000)))["os"].len(), MOST_TEXT);
    }

    #[test]
    fn a_failed_connection_says_what_is_missing_and_never_asks() {
        let of = |code, err: &str, password| { let (state, on, note) = judged(code, err, password); (state, on, note) };
        assert!(matches!(of(Some(255), "dev@box: Permission denied (publickey,password).", true), ("Online", true, n) if n.contains("password")));
        assert!(matches!(of(Some(255), "dev@box: Permission denied (publickey).", false), ("Online", true, n) if n.contains("key")));
        assert!(matches!(of(Some(255), "No ED25519 host key is known\nHost key verification failed.\n", false), ("Online", true, n) if n.contains("trusted")));
        assert_eq!(of(Some(255), "ssh: connect to host box port 22: Connection refused\r\n", false), ("Offline", false, "ssh: connect to host box port 22: Connection refused".into()));
        assert_eq!((of(None, "", false).0, of(Some(1), "'sh' is not recognized", false).0), ("Offline", "Online"));
        let host = Host { name: "box".into(), remote: Remote::Ssh { target: "dev@box".into(), port: None }, folder: "~".into(), password: true };
        let cmd = remote::quiet(&host, &["true"]);
        assert!(cmd.get_args().any(|a| a == "BatchMode=yes") && cmd.get_envs().next().is_none(), "with no saved password ssh may not ask for one");
    }

    #[test]
    fn adb_s_list_gives_phones_and_emulators_with_their_state() {
        let text = "* daemon not running; starting now at tcp:5037\n* daemon started successfully\nList of devices attached\nR5CT10ABCDE            device usb:1-1 product:o1s model:SM_G991B device:o1s transport_id:1\n-s                     device\nemulator-5554          device product:sdk model:sdk_gphone64 transport_id:2\n192.168.1.5:5555       unauthorized transport_id:3\n\n";
        let l = adb_list(text);
        assert_eq!(l.iter().map(|l| (l.serial.as_str(), l.state.as_str(), l.model.as_str())).collect::<Vec<_>>(), [("R5CT10ABCDE", "device", "SM G991B"), ("emulator-5554", "device", "sdk gphone64"), ("192.168.1.5:5555", "unauthorized", "")]);
        let d = android(&l[0], &read("nova.make=samsung\nnova.model=SM-G991B\nnova.os=Android 15\nnova.battery=82\nnova.charge=2\n"));
        assert_eq!((d.kind, d.name.as_str(), d.state, fact(&d.facts, "Model"), fact(&d.facts, "Battery")), (PHONE, "SM-G991B", "Connected", "samsung SM-G991B", "82%, charging"));
        let e = android(&l[1], &read("nova.avd=Medium_Phone_API_36\n"));
        assert_eq!((e.kind, e.name.as_str(), e.state), (SIMULATOR, "Medium Phone API 36", "Started"));
        let locked = android(&l[2], &HashMap::new());
        assert!(!locked.on && locked.name == "192.168.1.5:5555" && locked.note.contains("USB debugging"));
        let usb = "USB\\VID_05AC&PID_12A8&MI_00\\6&1\tApple iPhone\tApple Inc.\r\nSWD\\WPDBUSENUM\\X\tE:\\\tKingston\r\nUSB\\VID_04E8&PID_6860\\R5CT10ABCDE\tGalaxy S21\tSamsung\r\n";
        let p = portable(usb, &[d]);
        assert_eq!(p.iter().map(|d| (d.name.as_str(), fact(&d.facts, "Maker"))).collect::<Vec<_>>(), [("Apple iPhone", "Apple Inc.")], "drives and phones adb already listed are left out");
    }

    #[test]
    fn devicectl_s_list_gives_iphones() {
        let json = r#"{"result":{"devices":[{"identifier":"A1","connectionProperties":{"pairingState":"paired","transportType":"wired","tunnelState":"disconnected"},"deviceProperties":{"name":"Joe's iPhone","osVersionNumber":"26.1"},"hardwareProperties":{"marketingName":"iPhone 17","platform":"iOS","udid":"0000-1","internalStorageCapacity":256000000000,"cpuType":{"name":"arm64e"}}},{"identifier":"B2","connectionProperties":{"pairingState":"unpaired","tunnelState":"unavailable"}},{"name":"no id"}]}}"#;
        let d = apple(json);
        assert_eq!(d.len(), 2);
        assert_eq!((d[0].name.as_str(), d[0].system.as_str(), d[0].state, fact(&d[0].facts, "Disk"), fact(&d[0].facts, "Connection")), ("Joe's iPhone", "iOS 26.1", "Connected", "238 GB", "USB"));
        assert!(!d[1].on && d[1].note.contains("Trust") && apple("not json").is_empty());
    }

    #[test]
    #[ignore = "looks at this computer for real"]
    fn a_real_look_at_this_computer() {
        println!("{:#?}", here(None));
        let ssh = |t: &str| Remote::Ssh { target: t.into(), port: None };
        for remote in [ssh("nova@192.0.2.1"), ssh("nova@localhost"), Remote::Wsl { distro: "Ubuntu-24.04".into() }, Remote::Wsl { distro: "none".into() }] {
            println!("{:#?}", computer(&Host { name: "x".into(), remote, folder: "~".into(), password: false }, false));
        }
        println!("{:#?}", handhelds());
    }

    #[test]
    fn a_command_that_hangs_is_ended_and_what_it_said_is_kept() {
        let cmd = if cfg!(windows) { command("cmd.exe", &["/C", &format!("echo nova.os=x& {}\\System32\\ping.exe -n 30 127.0.0.1 > nul", std::env::var("SystemRoot").unwrap_or_default())]) } else { command("sh", &["-c", "echo nova.os=x; exec sleep 30"]) };
        let began = Instant::now();
        let said = run(cmd, Duration::from_millis(1500)).unwrap();
        assert!(said.code.is_none() && read(&said.text())["os"] == "x" && began.elapsed() < Duration::from_secs(15));
        assert!(run(command("nova-has-no-such-program", &[]), QUICK).is_none());
    }
}
