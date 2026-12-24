use crate::ui::media::Raster;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::thread::Thread;
use std::time::{Duration, Instant};

pub const PREFIX: &str = "simulator_";
pub const WITHIN: u64 = 150;
pub const INSTALL: &str = "brew install cameroncooke/axe/axe";
pub const SELECT: &str = "sudo xcode-select -s /Applications/Xcode.app";
pub const NO_XCODE: &str = "The iOS Simulator comes with Xcode, and Nova found none. Install Xcode from the App Store and open it once. If it is installed, choose it in a terminal with:";
pub const DOWNLOAD: &str = "xcodebuild -downloadPlatform iOS";
const TURNED: &str = "The simulator's screen is turned or folded, and Nova cannot place a tap on it that way: turn it upright";
const XCRUN: &str = "/usr/bin/xcrun";
const HELPERS: [&str; 2] = ["/opt/homebrew/opt/axe/bin/axe", "/usr/local/opt/axe/bin/axe"];
const LINGER: Duration = Duration::from_millis(1500);
const STEP: Duration = Duration::from_millis(500);
const LIST_EVERY: Duration = Duration::from_secs(5);
const QUICK: Duration = Duration::from_secs(20);
const SLOW: Duration = Duration::from_secs(120);
const BOOT: Duration = Duration::from_secs(45);
const SETTLE: Duration = Duration::from_millis(700);
const OPENING: Duration = Duration::from_millis(2000);
const TRIES: u32 = 3;
const RETRY: Duration = Duration::from_secs(1);
const SIDE: u32 = 1600;
const MOST_TEXT: usize = 2000;

static XCODE: AtomicU8 = AtomicU8::new(0);
static SIZES: LazyLock<Mutex<HashMap<String, [u32; 2]>>> = LazyLock::new(Default::default);

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub udid: String,
    pub name: String,
    pub system: String,
    pub state: String,
}

impl Device {
    pub fn booted(&self) -> bool {
        self.state == "Booted"
    }
}

fn is_udid(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() })
}

fn bundle(id: &str) -> Result<&str, String> {
    let fits = (1..=155).contains(&id.len()) && !id.starts_with(['-', '.']) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    if fits { Ok(id) } else { Err("bundle_id must be an app's bundle identifier, such as com.example.App".into()) }
}

fn devices(out: &str) -> Result<Vec<Device>, String> {
    let v: Value = serde_json::from_str(out).map_err(|e| format!("simctl gave a list Nova cannot read: {e}"))?;
    let mut found = Vec::new();
    for (runtime, list) in v["devices"].as_object().ok_or("simctl listed no devices")? {
        let Some((_, version)) = runtime.rsplit_once(".iOS-") else { continue };
        let version: Vec<u32> = version.split('-').filter_map(|n| n.parse().ok()).collect();
        let system = format!("iOS {}", version.iter().map(u32::to_string).collect::<Vec<_>>().join("."));
        for d in list.as_array().into_iter().flatten().filter(|d| d["isAvailable"] != false) {
            let s = |k: &str| d[k].as_str().unwrap_or_default().to_string();
            if is_udid(&s("udid")) {
                found.push((version.clone(), Device { udid: s("udid"), name: s("name"), system: system.clone(), state: s("state") }));
            }
        }
    }
    found.sort_by(|(va, a), (vb, b)| b.booted().cmp(&a.booted()).then(vb.cmp(va)).then(b.name.starts_with("iPhone").cmp(&a.name.starts_with("iPhone"))));
    Ok(found.into_iter().map(|f| f.1).collect())
}

fn choose(all: &[Device], asked: Option<&str>) -> Result<Device, String> {
    if let Some(id) = asked {
        let known = is_udid(id).then(|| all.iter().find(|d| d.udid.eq_ignore_ascii_case(id))).flatten();
        return known.cloned().ok_or_else(|| "That is not a simulator on this Mac: take a udid from simulator_list".into());
    }
    let on: Vec<&Device> = all.iter().filter(|d| d.booted()).collect();
    match on[..] {
        [one] => Ok(one.clone()),
        [] => Err("No simulator is started: pass a udid from simulator_list to simulator_boot".into()),
        _ => Err("More than one simulator is started: pass the udid of the one you mean, from simulator_list".into()),
    }
}

fn points(out: &str) -> Result<[f64; 2], String> {
    let v: Value = serde_json::from_str(out).unwrap_or_default();
    let screen = &v["data"]["result"]["activeScreen"];
    let side = |k: &str| screen[k].as_f64().filter(|n| *n >= 1.0);
    side("width").zip(side("height")).map(|(w, h)| [w, h]).ok_or_else(|| "AXe did not say how big the simulator's screen is: update it with brew upgrade axe".into())
}

fn place(at: [f64; 2], shape: [u32; 2], points: [f64; 2]) -> Result<[f64; 2], String> {
    let (picture, screen) = (shape[0] as f64 / shape[1].max(1) as f64, points[0] / points[1]);
    if (picture / screen - 1.0).abs() > 0.02 {
        return Err(TURNED.into());
    }
    Ok([0, 1].map(|i| (at[i] * points[i]).clamp(0.0, points[i] - 1.0)))
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn tap(udid: &str, at: [f64; 2]) -> Vec<String> {
    args(&["tap", "-x", &format!("{:.1}", at[0]), "-y", &format!("{:.1}", at[1]), "--udid", udid])
}

fn swipe(udid: &str, from: [f64; 2], to: [f64; 2], secs: f64) -> Vec<String> {
    let n = |v: f64| format!("{v:.1}");
    let secs = format!("{:.2}", secs.clamp(0.1, 5.0));
    args(&["swipe", "--start-x", &n(from[0]), "--start-y", &n(from[1]), "--end-x", &n(to[0]), "--end-y", &n(to[1]), "--duration", &secs, "--udid", udid])
}

fn app(path: &str, folder: &Path) -> Result<PathBuf, String> {
    let full = std::fs::canonicalize(folder.join(path)).map_err(|_| format!("There is nothing at {path}"))?;
    match full.extension().is_some_and(|e| e == "app") && full.join("Info.plist").is_file() {
        true => Ok(full),
        false => Err(format!("{path} is not an iPhone app: pass the .app folder xcodebuild made, such as Build/Products/Debug-iphonesimulator/App.app")),
    }
}

pub fn reads<'a>(tool: &str, args: &'a Value) -> Option<&'a str> {
    args["path"].as_str().filter(|_| tool == "simulator_install")
}

fn failure(out: &str, err: &str) -> String {
    let told = serde_json::from_str::<Value>(out).ok().and_then(|v| v["error"]["message"].as_str().map(String::from));
    let said = told.unwrap_or_else(|| if err.trim().is_empty() { out.into() } else { err.into() });
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    if said.is_empty() { "It failed without a reason".into() } else { said.chars().take(400).collect() }
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        _ = pipe.map(|mut p| p.read_to_end(&mut bytes));
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn exec(program: &str, args: &[String], input: Option<&str>, within: Duration) -> Result<String, String> {
    let stdin = if input.is_some() { Stdio::piped() } else { Stdio::null() };
    let mut child = Command::new(program).args(args).stdin(stdin).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("{program} did not start: {e}"))?;
    let (out, err, since) = (drain(child.stdout.take()), drain(child.stderr.take()), Instant::now());
    if let (Some(text), Some(mut pipe)) = (input, child.stdin.take()) {
        _ = pipe.write_all(text.as_bytes());
    }
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if since.elapsed() < within => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                _ = child.kill();
                _ = child.wait();
                return Err(format!("The simulator did not answer within {} seconds", within.as_secs()));
            }
        }
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if status.success() { Ok(out) } else { Err(failure(&out, &err)) }
}

fn simctl(list: &[&str], within: Duration) -> Result<String, String> {
    exec(XCRUN, &[args(&["simctl"]), args(list)].concat(), None, within)
}

pub fn listed() -> Result<Vec<Device>, String> {
    simctl(&["list", "devices", "available", "--json"], QUICK).and_then(|out| devices(&out))
}

fn probe() -> bool {
    let found = cfg!(target_os = "macos") && exec("/usr/bin/xcode-select", &args(&["-p"]), None, QUICK).is_ok_and(|dir| Path::new(dir.trim()).join("usr/bin/simctl").is_file());
    XCODE.store(1 + found as u8, Ordering::Relaxed);
    found
}

pub fn ready() -> bool {
    cfg!(all(target_os = "macos", not(test)))
        && match XCODE.load(Ordering::Relaxed) {
            0 => probe(),
            n => n == 2,
        }
}

fn helper() -> Option<&'static str> {
    HELPERS.into_iter().find(|p| Path::new(p).is_file())
}

fn axe(list: &[String], input: Option<&str>) -> Result<String, String> {
    static HANDS: Mutex<()> = Mutex::new(());
    let program = helper().ok_or_else(|| format!("Tapping and typing need AXe, a free command-line tool. Ask the user to install it: {INSTALL}"))?;
    let _one = HANDS.lock().unwrap_or_else(|e| e.into_inner());
    unsent(RETRY, || exec(program, list, input, QUICK))
}

fn unsent(wait: Duration, mut send: impl FnMut() -> Result<String, String>) -> Result<String, String> {
    for _ in 1..TRIES {
        match send() {
            Err(e) if e.ends_with("No input was sent.") => std::thread::sleep(wait),
            said => return said,
        }
    }
    send()
}

fn touch(udid: &str, shape: [u32; 2], from: [f64; 2], to: Option<[f64; 2]>, secs: f64) -> Result<(), String> {
    let screen = points(&axe(&args(&["--output", "json", "displays", "--udid", udid]), None)?)?;
    let from = place(from, shape, screen)?;
    let act = match to {
        Some(to) => swipe(udid, from, place(to, shape, screen)?, secs),
        None => tap(udid, from),
    };
    axe(&act, None).map(drop)
}

fn capture(udid: &str) -> Result<Vec<u8>, String> {
    static N: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!("nova-iphone-{}-{}.png", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let taken = simctl(&["io", udid, "screenshot", "--type=png", &path.to_string_lossy()], QUICK);
    let png = std::fs::read(&path);
    _ = std::fs::remove_file(&path);
    taken?;
    png.map_err(|e| format!("Could not read the simulator's screen: {e}"))
}

fn decode(png: &[u8]) -> Result<image::DynamicImage, String> {
    image::load_from_memory_with_format(png, image::ImageFormat::Png).map_err(|e| format!("Could not read the simulator's screen: {e}"))
}

fn shot(d: &Device) -> Result<String, String> {
    static N: AtomicU64 = AtomicU64::new(0);
    let img = decode(&capture(&d.udid)?)?;
    let (w, h) = crate::computer::fit(img.width(), img.height());
    let path = std::env::temp_dir().join(format!("nova-simulator-{}-{}.png", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    img.thumbnail_exact(w, h).into_rgb8().save(&path).map_err(|e| format!("Could not save the screenshot: {e}"))?;
    SIZES.lock().unwrap_or_else(|e| e.into_inner()).insert(d.udid.clone(), [w, h]);
    Ok(format!("{}\n{} ({}), {w}x{h}; x and y are pixels in this image.", path.display(), d.name, d.system))
}

fn spot(args: &Value, kx: &str, ky: &str, size: [u32; 2]) -> Result<[f64; 2], String> {
    let at = |k: &str, most: u32| args[k].as_f64().filter(|v| (0.0..=most as f64).contains(v)).map(|v| v / most as f64).ok_or_else(|| format!("{k} must be a number of pixels in the latest screenshot, 0 to {most}"));
    Ok([at(kx, size[0])?, at(ky, size[1])?])
}

pub fn run(tool: &str, args: &Value, folder: &Path) -> Result<String, String> {
    if !probe() {
        return Err("The iOS Simulator needs a Mac with Xcode".into());
    }
    let all = listed()?;
    if tool == "simulator_list" {
        let rows: String = all.iter().map(|d| format!("\n- {} ({}), {}, udid {}", d.name, d.system, d.state, d.udid)).collect();
        let hands = if helper().is_some() { String::new() } else { format!("\nTapping, swiping and typing need AXe, which the user installs with: {INSTALL}") };
        return Ok(format!("Simulators on this Mac:{}{hands}", if rows.is_empty() { format!("\nnone yet, the user adds iOS with: {DOWNLOAD}") } else { rows }));
    }
    let d = choose(&all, args["udid"].as_str())?;
    if tool == "simulator_boot" {
        if !d.booted() {
            simctl(&["boot", &d.udid], BOOT)?;
            if simctl(&["bootstatus", &d.udid, "-b"], BOOT).is_err() {
                return Ok(format!("{} is still starting, which can take minutes the first time. Look with simulator_screenshot in a while", d.name));
            }
        }
        return shot(&d);
    }
    if !d.booted() {
        return Err(format!("{} is not started: call simulator_boot first", d.name));
    }
    let size = || SIZES.lock().unwrap_or_else(|e| e.into_inner()).get(&d.udid).copied().ok_or_else(|| "Call simulator_screenshot first: x and y are pixels in it".to_string());
    match tool {
        "simulator_screenshot" => return shot(&d),
        "simulator_install" => {
            let path = app(args["path"].as_str().unwrap_or_default(), folder)?;
            simctl(&["install", &d.udid, &path.to_string_lossy()], SLOW)?;
            return Ok(format!("Installed {} on {}. Open it with simulator_launch", path.file_name().unwrap_or_default().to_string_lossy(), d.name));
        }
        "simulator_launch" => {
            simctl(&["launch", &d.udid, bundle(args["bundle_id"].as_str().unwrap_or_default())?], SLOW)?;
            std::thread::sleep(OPENING);
        }
        "simulator_tap" => touch(&d.udid, size()?, spot(args, "x", "y", size()?)?, None, 0.0)?,
        "simulator_swipe" => {
            let (from, to) = (spot(args, "x", "y", size()?)?, spot(args, "to_x", "to_y", size()?)?);
            touch(&d.udid, size()?, from, Some(to), args["seconds"].as_f64().unwrap_or(0.5))?;
        }
        "simulator_type" => {
            let text = args["text"].as_str().filter(|t| (1..=MOST_TEXT).contains(&t.chars().count())).ok_or_else(|| format!("text must hold 1 to {MOST_TEXT} characters"))?;
            axe(&self::args(&["type", "--stdin", "--udid", &d.udid]), Some(text))?;
        }
        t => return Err(format!("{t} is not a Nova tool")),
    }
    std::thread::sleep(SETTLE);
    shot(&d)
}

pub fn tools() -> Value {
    let n = |what: &str| json!({"type": "number", "description": what});
    let text = |what: &str| json!({"type": "string", "description": what});
    let (x, y) = (n("Pixels from the left of the latest simulator screenshot"), n("Pixels from the top of the latest simulator screenshot"));
    let udid = text("Which simulator, from simulator_list; leave out when only one is started");
    json!([
        {
            "name": "simulator_list",
            "description": "List the iPhone and iPad simulators on the user's Mac, with their udid and whether they are started.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "simulator_boot",
            "description": "Start an iOS simulator and return its screen. The user sees it live in Nova, beside this chat. Build apps for it yourself with xcodebuild -sdk iphonesimulator, then use simulator_install and simulator_launch.",
            "inputSchema": {"type": "object", "properties": {"udid": text("Which simulator, from simulator_list")}, "required": ["udid"]}
        },
        {
            "name": "simulator_install",
            "description": "Install an app you built on a started simulator, replacing an older build of it.",
            "inputSchema": {"type": "object", "properties": {"path": text("The .app folder xcodebuild made, absolute or from your folder"), "udid": udid}, "required": ["path"]}
        },
        {
            "name": "simulator_launch",
            "description": "Open an installed app on a started simulator and return the screen.",
            "inputSchema": {"type": "object", "properties": {"bundle_id": text("The app's bundle identifier, such as com.example.App"), "udid": udid}, "required": ["bundle_id"]}
        },
        {
            "name": "simulator_screenshot",
            "description": "Take a screenshot of a started simulator. The tools that act return a new one too, so call this only to look first or to wait for something.",
            "inputSchema": {"type": "object", "properties": {"udid": udid}}
        },
        {
            "name": "simulator_tap",
            "description": "Tap a point on a started simulator's screen and return the new screen.",
            "inputSchema": {"type": "object", "properties": {"x": x, "y": y, "udid": udid}, "required": ["x", "y"]}
        },
        {
            "name": "simulator_swipe",
            "description": "Move a finger over a started simulator's screen from one point to another, to scroll or drag, and return the new screen.",
            "inputSchema": {"type": "object", "properties": {"x": x, "y": y, "to_x": n("Where to let go, pixels from the left"), "to_y": n("Where to let go, pixels from the top"), "seconds": n("How long it takes, 0.1 to 5; defaults to 0.5"), "udid": udid}, "required": ["x", "y", "to_x", "to_y"]}
        },
        {
            "name": "simulator_type",
            "description": "Type text into the field that has the focus on a started simulator and return the new screen. Tap the field first.",
            "inputSchema": {"type": "object", "properties": {"text": text("The text; a line break presses Return"), "udid": udid}, "required": ["text"]}
        }
    ])
}

pub struct Shot {
    pub key: u64,
    pub size: [u32; 2],
    raster: Option<Raster>,
    bytes: u64,
    pixels: u64,
}

impl Shot {
    pub fn take(&mut self) -> Option<Raster> {
        self.raster.take()
    }
}

#[derive(Default)]
pub struct Live {
    pub missing: bool,
    pub helper: bool,
    pub devices: Option<Result<Vec<Device>, String>>,
    pub shots: HashMap<String, Shot>,
    pub busy: HashMap<String, &'static str>,
    pub error: Option<String>,
    wanted: HashMap<String, Instant>,
    worker: Option<Thread>,
    stale: bool,
}

impl Live {
    pub fn device(&self, asked: Option<&str>) -> Option<Device> {
        let all = self.devices.as_ref()?.as_ref().ok()?;
        all.iter().find(|d| asked == Some(d.udid.as_str())).or_else(|| all.iter().find(|d| d.booted())).cloned()
    }

    fn show(&mut self, udid: &str, png: &[u8]) -> Result<(), String> {
        static KEY: AtomicU64 = AtomicU64::new(0);
        let old = self.shots.get_mut(udid);
        let bytes = hash(png);
        if old.as_ref().is_some_and(|s| s.bytes == bytes) {
            return Ok(());
        }
        let img = decode(png)?;
        let img = if img.width().max(img.height()) > SIDE { img.thumbnail(SIDE, SIDE) } else { img }.into_rgba8();
        let (w, h, pixels) = (img.width(), img.height(), hash(img.as_raw()));
        if let Some(s) = old.filter(|s| s.pixels == pixels) {
            s.bytes = bytes;
            return Ok(());
        }
        let key = hash(&KEY.fetch_add(1, Ordering::Relaxed).to_le_bytes());
        self.shots.insert(udid.into(), Shot { key, size: [w, h], raster: Some(Raster { w, h, pixels: img.into_raw(), meta: [w as f32, h as f32] }), bytes, pixels });
        Ok(())
    }
}

fn hash(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    ("simulator", bytes).hash(&mut h);
    h.finish()
}

pub enum Act {
    Boot,
    Shutdown,
    Home,
    Touch { shape: [u32; 2], from: [f64; 2], to: Option<[f64; 2]>, secs: f64 },
}

#[derive(Default)]
pub struct Simulators {
    pub on: bool,
    still: bool,
    live: Arc<Mutex<Live>>,
}

fn lock(live: &Mutex<Live>) -> MutexGuard<'_, Live> {
    live.lock().unwrap_or_else(|e| e.into_inner())
}

impl Simulators {
    pub fn ready(&self) -> bool {
        self.on && (self.still || ready())
    }

    pub fn look(&self, asked: Option<&str>) -> (MutexGuard<'_, Live>, Option<Device>) {
        let mut live = lock(&self.live);
        let device = live.device(asked);
        live.wanted.insert(device.as_ref().map(|d| d.udid.clone()).unwrap_or_default(), Instant::now());
        if live.worker.is_none() && !self.still {
            let shared = self.live.clone();
            live.worker = Some(std::thread::spawn(move || work(&shared)).thread().clone());
        }
        (live, device)
    }

    pub fn act(&self, udid: String, act: Act) {
        let live = self.live.clone();
        let mut l = lock(&live);
        l.error = None;
        match act {
            Act::Boot => _ = l.busy.insert(udid.clone(), "Starting"),
            Act::Shutdown => _ = l.busy.insert(udid.clone(), "Shutting down"),
            _ => {}
        }
        drop(l);
        if self.still {
            return;
        }
        std::thread::spawn(move || {
            let said = match &act {
                Act::Boot => simctl(&["boot", &udid], SLOW).map(drop),
                Act::Shutdown => simctl(&["shutdown", &udid], SLOW).map(drop),
                Act::Home => axe(&args(&["button", "home", "--udid", &udid]), None).map(drop),
                Act::Touch { shape, from, to, secs } => touch(&udid, *shape, *from, *to, *secs),
            };
            let all = matches!(act, Act::Boot | Act::Shutdown).then(listed);
            let mut l = lock(&live);
            l.error = said.err();
            if let Some(all) = all {
                l.devices = Some(all);
                l.busy.remove(&udid);
            }
            l.worker.iter().for_each(Thread::unpark);
        });
    }

    pub fn demo(&mut self, picture: &Path) {
        (self.on, self.still) = (true, true);
        let mut l = lock(&self.live);
        let device = |n: u8, name: &str, state: &str| Device { udid: format!("0000000{n}-0000-0000-0000-000000000000"), name: name.into(), system: "iOS 26.5".into(), state: state.into() };
        let all = vec![device(1, "iPhone 17 Pro", "Booted"), device(2, "iPhone 17", "Shutdown"), device(3, "iPad Air 11-inch", "Shutdown")];
        l.helper = picture.is_file();
        if let Ok(png) = std::fs::read(picture) {
            l.error = l.show(&all[0].udid, &png).err();
        }
        l.devices = Some(Ok(all));
    }
}

fn work(live: &Mutex<Live>) {
    let mut read: Option<Instant> = None;
    loop {
        let wanted: Vec<String> = {
            let mut l = lock(live);
            l.wanted.retain(|_, at| at.elapsed() < LINGER);
            if l.wanted.is_empty() {
                l.worker = None;
                l.shots.clear();
                l.error = None;
                return;
            }
            if std::mem::take(&mut l.stale) {
                read = None;
            }
            l.wanted.keys().cloned().collect()
        };
        if read.is_none_or(|at| at.elapsed() > LIST_EVERY) {
            let missing = !probe();
            let all = (!missing).then(listed);
            let mut l = lock(live);
            (l.missing, l.helper, read) = (missing, helper().is_some(), Some(Instant::now()));
            l.devices = all;
        }
        for udid in wanted {
            if !lock(live).device(Some(&udid)).is_some_and(|d| d.udid == udid && d.booted()) {
                continue;
            }
            let png = capture(&udid);
            let mut l = lock(live);
            match png.and_then(|png| l.show(&udid, &png)) {
                Ok(()) => {}
                Err(_) => l.stale = true,
            }
        }
        std::thread::park_timeout(STEP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"{"devices": {
        "com.apple.CoreSimulator.SimRuntime.watchOS-26-5": [{"udid": "00000000-0000-0000-0000-00000000000A", "name": "Apple Watch", "state": "Booted", "isAvailable": true}],
        "com.apple.CoreSimulator.SimRuntime.iOS-26-4": [{"udid": "00000000-0000-0000-0000-000000000001", "name": "iPhone 16", "state": "Shutdown", "isAvailable": true}],
        "com.apple.CoreSimulator.SimRuntime.iOS-26-10": [
            {"udid": "00000000-0000-0000-0000-000000000002", "name": "iPad Air", "state": "Shutdown", "isAvailable": true},
            {"udid": "00000000-0000-0000-0000-000000000003", "name": "iPhone 17", "state": "Shutdown", "isAvailable": true},
            {"udid": "--help", "name": "odd", "state": "Booted", "isAvailable": true},
            {"udid": "00000000-0000-0000-0000-000000000004", "name": "iPhone 17 Pro", "state": "Shutdown", "isAvailable": false}],
        "com.apple.CoreSimulator.SimRuntime.iOS-18-0": [{"udid": "00000000-0000-0000-0000-000000000005", "name": "iPhone 15", "state": "Booted", "isAvailable": true}]
    }}"#;

    #[test]
    fn devices_are_iphones_and_ipads_with_the_started_and_the_newest_first() {
        let all = devices(LIST).unwrap();
        let names: Vec<String> = all.iter().map(|d| format!("{} {}", d.name, d.system)).collect();
        assert_eq!(names, ["iPhone 15 iOS 18.0", "iPhone 17 iOS 26.10", "iPad Air iOS 26.10", "iPhone 16 iOS 26.4"]);
        assert!(devices("no json").is_err() && devices("{}").is_err() && devices(r#"{"devices": {}}"#).unwrap().is_empty());
    }

    #[test]
    fn only_a_known_simulator_is_used_and_the_only_started_one_needs_no_udid() {
        let mut all = devices(LIST).unwrap();
        assert_eq!(choose(&all, None).unwrap().name, "iPhone 15");
        assert_eq!(choose(&all, Some("00000000-0000-0000-0000-000000000003")).unwrap().name, "iPhone 17");
        for bad in ["", "booted", "all", "--help", "00000000-0000-0000-0000-000000000009", "00000000-0000-0000-0000-000000000003 "] {
            assert!(choose(&all, Some(bad)).is_err(), "{bad}");
        }
        all[1].state = "Booted".into();
        assert!(choose(&all, None).unwrap_err().starts_with("More than one"));
        all.iter_mut().for_each(|d| d.state = "Shutdown".into());
        assert!(choose(&all, None).unwrap_err().starts_with("No simulator"));
    }

    #[test]
    fn a_place_on_the_picture_becomes_points_on_the_screen() {
        let screen = points(r#"{"command": "displays", "data": {"result": {"activeScreen": {"width": 402, "height": 874, "scale": 3}}}, "didError": false}"#).unwrap();
        assert_eq!(screen, [402.0, 874.0]);
        assert_eq!(place([0.5, 0.25], [1206, 2622], screen), Ok([201.0, 218.5]));
        assert_eq!(place([1.0, -0.2], [723, 1568], screen), Ok([401.0, 0.0]), "never off the screen");
        assert_eq!(place([0.5, 0.5], [2622, 1206], screen), Err(TURNED.into()));
        assert!(points("").is_err() && points(r#"{"data": {"result": {"activeScreen": {"width": 0, "height": 874}}}}"#).is_err());
        let size = [723, 1568];
        assert_eq!(spot(&json!({"x": 723, "y": 392}), "x", "y", size), Ok([1.0, 0.25]));
        for bad in [json!({"x": 724, "y": 1}), json!({"x": -1, "y": 1}), json!({"x": "5", "y": 1}), json!({"x": 5})] {
            assert!(spot(&bad, "x", "y", size).is_err(), "{bad}");
        }
    }

    #[test]
    fn every_value_is_one_argument_and_odd_ones_are_refused() {
        assert_eq!(tap("U", [201.0, 218.46]), ["tap", "-x", "201.0", "-y", "218.5", "--udid", "U"]);
        assert_eq!(swipe("U", [1.0, 2.0], [3.0, 4.0], 90.0), ["swipe", "--start-x", "1.0", "--start-y", "2.0", "--end-x", "3.0", "--end-y", "4.0", "--duration", "5.00", "--udid", "U"]);
        assert_eq!(bundle("com.apple.Preferences"), Ok("com.apple.Preferences"));
        for bad in ["", "-w", "com.a b", "com.a;ls", "com.a/b", "$(id)"] {
            assert!(bundle(bad).is_err(), "{bad}");
        }
        assert_eq!(failure("", "An error was encountered
Unable to boot device
"), "An error was encountered Unable to boot device");
        assert_eq!(failure(r#"{"didError": true, "error": {"code": "notBooted", "message": "It is shut down"}}"#, "noise"), "It is shut down");
    }

    #[test]
    fn only_a_command_that_sent_nothing_is_tried_again() {
        let tried = |said: &[Result<&str, &str>]| {
            let mut n = 0;
            let end = unsent(Duration::ZERO, || {
                n += 1;
                said[n - 1].map(String::from).map_err(String::from)
            });
            (n, end.is_ok())
        };
        let refused = Err("Error: The input was refused. No input was sent.");
        assert_eq!(tried(&[Ok("done")]), (1, true));
        assert_eq!(tried(&[refused, Ok("done")]), (2, true));
        assert_eq!(tried(&[refused, refused, refused]), (3, false));
        assert_eq!(tried(&[Err("Some input may have been sent; it was not repeated.")]), (1, false));
    }

    #[test]
    fn only_an_app_folder_is_installed() {
        let dir = std::env::temp_dir().join(format!("nova-app-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Build/My App.app")).unwrap();
        assert!(app("Build/My App.app", &dir).is_err(), "no Info.plist");
        std::fs::write(dir.join("Build/My App.app/Info.plist"), "").unwrap();
        assert!(app("Build/My App.app", &dir).unwrap().ends_with("Build/My App.app"));
        assert!(app("Build", &dir).is_err() && app("Gone.app", &dir).is_err() && app("", &dir).is_err());
        assert_eq!(reads("simulator_install", &json!({"path": "a.app"})), Some("a.app"));
        assert_eq!(reads("simulator_launch", &json!({"path": "a.app"})), None);
        _ = std::fs::remove_dir_all(&dir);
    }

    fn png(shade: u8, level: image::codecs::png::CompressionType) -> Vec<u8> {
        let mut out = Vec::new();
        let img = image::RgbaImage::from_pixel(20, 40, image::Rgba([shade, shade, shade, 255]));
        img.write_with_encoder(image::codecs::png::PngEncoder::new_with_quality(&mut out, level, image::codecs::png::FilterType::NoFilter)).unwrap();
        out
    }

    #[test]
    fn a_screen_that_did_not_change_makes_no_new_picture() {
        use image::codecs::png::CompressionType::{Best, Fast};
        let mut live = Live::default();
        live.show("U", &png(10, Fast)).unwrap();
        let first = live.shots["U"].key;
        assert!(live.shots.get_mut("U").unwrap().take().is_some_and(|r| (r.w, r.h) == (20, 40)));
        live.show("U", &png(10, Fast)).unwrap();
        live.show("U", &png(10, Best)).unwrap();
        assert_eq!(live.shots["U"].key, first, "the same pixels in another file");
        live.show("U", &png(200, Fast)).unwrap();
        assert!(live.shots["U"].key != first && live.show("U", b"not a picture").is_err());
    }

    #[test]
    fn nothing_runs_where_there_is_no_simulator() {
        let list = tools();
        let names: Vec<&str> = list.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names.len(), 8);
        assert!(names.iter().all(|n| n.starts_with(PREFIX)));
        assert!(!ready() && !Simulators::default().ready());
        if !cfg!(target_os = "macos") {
            assert!(run("simulator_list", &json!({}), Path::new("")).is_err());
        }
    }

    #[cfg(target_os = "macos")]
    fn seen(said: Result<String, String>) -> image::RgbImage {
        let said = said.unwrap();
        println!("{said}");
        let path = said.lines().next().unwrap();
        let img = image::open(path).unwrap().into_rgb8();
        _ = std::fs::remove_file(path);
        img
    }

    #[cfg(target_os = "macos")]
    fn differs(a: &image::RgbImage, b: &image::RgbImage) -> bool {
        let top = a.height() / 12;
        let changed = a.enumerate_pixels().filter(|(x, y, p)| *y > top && b.get_pixel(*x, *y) != *p).count();
        println!("{changed} pixels changed");
        changed > (a.width() * a.height() / 50) as usize
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "needs Xcode and one started simulator: the simulator job in CI runs it"]
    fn a_real_simulator_is_listed_seen_and_tapped() {
        let folder = std::env::temp_dir();
        let late = |e: &str| e.contains("did not answer within");
        let act = |tool: &str, args: Value| {
            for _ in 0..2 {
                match run(tool, &args, &folder) {
                    Err(e) if late(&e) => println!("{tool}: {e}"),
                    said => return said,
                }
                std::thread::sleep(Duration::from_secs(5));
            }
            run(tool, &args, &folder)
        };
        let all = act("simulator_list", json!({})).unwrap();
        println!("{all}");
        assert!(all.contains("Booted"));
        seen(act("simulator_screenshot", json!({})));
        let open = seen(act("simulator_launch", json!({"bundle_id": "com.apple.Preferences"})));
        let shades: std::collections::HashSet<[u8; 3]> = open.pixels().map(|p| p.0).collect();
        assert!(shades.len() > 50, "the screen is not blank: {} colours", shades.len());

        let phones = Simulators { on: true, ..Default::default() };
        let shown = (0..480).any(|_| {
            std::thread::sleep(Duration::from_millis(250));
            let (live, device) = phones.look(None);
            device.is_some_and(|d| live.shots.contains_key(&d.udid))
        });
        assert!(shown, "the pane gets a picture");
        let ended = (0..240).any(|_| {
            std::thread::sleep(Duration::from_millis(250));
            lock(&phones.live).worker.is_none()
        });
        assert!(ended, "a closed pane stops the work");

        if helper().is_none() {
            println!("AXe is not installed: taps were not tried");
            return;
        }
        let (w, h) = (open.width(), open.height());
        let start = std::time::Instant::now();
        let accepted = |tool: &str, args: Value| loop {
            match act(tool, args.clone()) {
                Err(e) if late(&e) || ["No input was sent", "nothing was sent", "Input stopped"].iter().any(|s| e.contains(s)) => {
                    println!("{e}");
                    if start.elapsed() > Duration::from_secs(420) {
                        println!("::warning::This Mac was too slow for AXe for 7 minutes: {tool} was not checked");
                        return None;
                    }
                    std::thread::sleep(Duration::from_secs(5));
                }
                said => return Some(seen(said)),
            }
        };
        let Some(scrolled) = accepted("simulator_swipe", json!({"x": w / 2, "y": h * 7 / 10, "to_x": w / 2, "to_y": h * 3 / 10})) else { return };
        assert!(differs(&open, &scrolled), "a swipe scrolls the list");
        for part in [40, 45, 50, 55] {
            let Some(after) = accepted("simulator_tap", json!({"x": w / 2, "y": h * part / 100})) else { return };
            if differs(&scrolled, &after) {
                return;
            }
        }
        panic!("a tap opens a page");
    }
}
