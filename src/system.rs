mod extra;

pub use extra::Details;
use extra::Extra;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_millis(1500);
const FIRST: Duration = Duration::from_millis(400);
const UNSEEN: Duration = Duration::from_secs(3);
const SLACK: f64 = 5.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub cpu: Option<f32>,
    pub memory: Option<[u64; 2]>,
    pub disk: Option<[u64; 2]>,
    pub gpu: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Use {
    pub id: String,
    pub processes: usize,
    pub cpu: f32,
    pub memory: u64,
    pub disk: Option<u64>,
    pub gpu: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub ready: bool,
    pub totals: Totals,
    pub chats: Vec<Use>,
    pub details: Option<Details>,
}

#[derive(Default)]
struct Watch {
    seen: Option<Instant>,
    running: bool,
    chats: Vec<(String, Option<u32>)>,
    homes: Vec<PathBuf>,
    detailed: bool,
    shown: Arc<Snapshot>,
}

#[derive(Clone, Default)]
pub struct Monitor(Arc<Mutex<Watch>>);

impl Monitor {
    pub fn watch(&self, chats: Vec<(String, Option<u32>)>, homes: &[PathBuf], detailed: bool) -> Arc<Snapshot> {
        let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        (w.seen, w.chats, w.homes, w.detailed) = (Some(Instant::now()), chats, homes.to_vec(), detailed);
        if !w.running && !cfg!(test) {
            w.running = true;
            let monitor = self.clone();
            std::thread::spawn(move || monitor.run());
        }
        w.shown.clone()
    }

    fn run(&self) {
        let (mut source, mut before): (Source, Option<Raw>) = (Source::default(), None);
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        loop {
            let (chats, homes, detailed) = {
                let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
                if w.seen.is_none_or(|t| t.elapsed() > UNSEEN) {
                    (w.running, w.shown) = (false, Arc::default());
                    return;
                }
                (w.chats.clone(), w.homes.clone(), w.detailed)
            };
            let now = source.read(detailed);
            let shown = measure(before.as_ref(), &now, &roots(&chats, &homes), cores);
            self.0.lock().unwrap_or_else(|e| e.into_inner()).shown = Arc::new(shown);
            std::thread::sleep(if before.as_ref().is_some_and(|b| b.extra.is_some() == detailed) { EVERY } else { FIRST });
            before = Some(now);
        }
    }
}

struct Root {
    id: String,
    pid: u32,
    by: f64,
}

fn roots(chats: &[(String, Option<u32>)], homes: &[PathBuf]) -> Vec<Root> {
    let spawned = chats.iter().filter_map(|(id, pid)| Some(Root { id: id.clone(), pid: (*pid)?, by: f64::MAX }));
    let sessions = homes.iter().flat_map(|h| crate::agents::watch::processes(h)).filter(|s| chats.iter().any(|c| c.0 == s.0));
    spawned.chain(sessions.map(|(id, pid, by)| Root { id, pid, by })).collect()
}

#[derive(Clone, Debug, Default)]
struct Proc {
    pid: u32,
    parent: u32,
    born: f64,
    cpu: f64,
    memory: u64,
    io: Option<u64>,
}

struct Raw {
    at: Instant,
    procs: Vec<Proc>,
    busy: Option<[f64; 2]>,
    memory: Option<[u64; 2]>,
    disk: Option<[u64; 2]>,
    gpu: Option<Vec<(u32, String, f32)>>,
    extra: Option<Extra>,
}

fn owners(procs: &[Proc], roots: &[Root]) -> HashMap<u32, String> {
    let by: HashMap<u32, &Proc> = procs.iter().map(|p| (p.pid, p)).collect();
    let owner = |p: &Proc| {
        let mut at = p;
        for _ in 0..procs.len() {
            if let Some(r) = roots.iter().find(|r| r.pid == at.pid && at.born <= r.by + SLACK) {
                return Some((p.pid, r.id.clone()));
            }
            let up = by.get(&at.parent).filter(|u| u.pid != at.pid && u.born <= at.born)?;
            at = up;
        }
        None
    };
    procs.iter().filter_map(owner).collect()
}

fn busiest<'a>(engines: impl Iterator<Item = &'a (u32, String, f32)>) -> f32 {
    let mut by: HashMap<&str, f32> = HashMap::new();
    engines.for_each(|(_, engine, used)| *by.entry(engine).or_default() += used);
    by.into_values().fold(0.0, f32::max).clamp(0.0, 1.0)
}

fn measure(before: Option<&Raw>, now: &Raw, roots: &[Root], cores: f64) -> Snapshot {
    let secs = before.map_or(0.0, |b| now.at.duration_since(b.at).as_secs_f64());
    let old: HashMap<u32, &Proc> = before.iter().flat_map(|b| &b.procs).map(|p| (p.pid, p)).collect();
    let since = |p: &Proc| {
        let was = old.get(&p.pid).filter(|o| (o.born - p.born).abs() < 2.0);
        (p.cpu - was.map_or(0.0, |o| o.cpu), p.io.map(|io| io.saturating_sub(was.and_then(|o| o.io).unwrap_or(0))))
    };
    let share = |spent: f64| if secs > 0.0 { (spent / secs / cores).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let owned = owners(&now.procs, roots);
    let mut ids: Vec<&String> = Vec::new();
    roots.iter().for_each(|r| if !ids.contains(&&r.id) { ids.push(&r.id) });
    let chats = ids.into_iter().filter_map(|id| {
        let mine: Vec<&Proc> = now.procs.iter().filter(|p| owned.get(&p.pid) == Some(id)).collect();
        let moved: Vec<u64> = mine.iter().filter_map(|p| since(p).1).collect();
        (!mine.is_empty()).then(|| Use {
            id: id.clone(),
            processes: mine.len(),
            cpu: share(mine.iter().map(|p| since(p).0.max(0.0)).sum()),
            memory: mine.iter().map(|p| p.memory).sum(),
            disk: (!moved.is_empty()).then(|| if secs > 0.0 { (moved.iter().sum::<u64>() as f64 / secs) as u64 } else { 0 }),
            gpu: now.gpu.as_ref().map(|g| busiest(g.iter().filter(|e| owned.get(&e.0) == Some(id)))),
        })
    });
    let cpu = before.and_then(|b| match (b.busy, now.busy) {
        (Some([was, all_was]), Some([is, all])) => (all > all_was).then(|| ((is - was) / (all - all_was)).clamp(0.0, 1.0) as f32),
        _ => (!now.procs.is_empty()).then(|| share(now.procs.iter().map(|p| since(p).0.max(0.0)).sum())),
    });
    let totals = Totals { cpu, memory: now.memory, disk: now.disk, gpu: now.gpu.as_ref().map(|g| busiest(g.iter())) };
    Snapshot { ready: before.is_some(), totals, chats: chats.collect(), details: extra::details(before, now) }
}

#[cfg(any(target_os = "linux", test))]
fn proc_stat(text: &str, ticks: f64, page: u64, boot: f64) -> Option<Proc> {
    let (head, rest) = text.rsplit_once(')')?;
    let f: Vec<&str> = rest.split_whitespace().collect();
    let n = |i: usize| f.get(i)?.parse::<u64>().ok();
    Some(Proc { pid: head.split(' ').next()?.parse().ok()?, parent: n(1)? as u32, born: boot + n(19)? as f64 / ticks, cpu: (n(11)? + n(12)?) as f64 / ticks, memory: n(21)? * page, io: None })
}

#[cfg(any(target_os = "linux", test))]
fn cpu_line(text: &str) -> Option<[f64; 2]> {
    let n: Vec<f64> = text.lines().next()?.strip_prefix("cpu ")?.split_whitespace().take(8).filter_map(|n| n.parse().ok()).collect();
    let all: f64 = n.iter().sum();
    (n.len() >= 5).then(|| [all - n[3] - n[4], all])
}

#[cfg(any(target_os = "linux", test))]
fn field(text: &str, name: &str) -> Option<u64> {
    text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix([':', ' '])?.split_whitespace().next()?.parse().ok())
}

#[cfg(any(target_os = "macos", test))]
fn clock(text: &str) -> Option<f64> {
    let (days, rest) = text.split_once('-').unwrap_or(("0", text));
    let secs = rest.split(':').try_fold(0.0, |sum, part| Some(sum * 60.0 + part.parse::<f64>().ok()?))?;
    Some(days.parse::<f64>().ok()? * 86_400.0 + secs)
}

#[cfg(any(target_os = "macos", test))]
fn ps_line(line: &str, now: f64) -> Option<Proc> {
    let mut f = line.split_whitespace();
    let (pid, parent) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?);
    Some(Proc { pid, parent, born: now - clock(f.next()?)?, cpu: clock(f.next()?)?, memory: f.next()?.parse::<u64>().ok()? * 1024, io: None })
}

#[cfg(any(target_os = "macos", test))]
fn vm_stat(text: &str) -> Option<u64> {
    let page: u64 = text.split_once("page size of ")?.1.split(' ').next()?.parse().ok()?;
    let pages = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)?.trim().trim_end_matches('.').parse::<u64>().ok());
    Some((pages("Pages active:")? + pages("Pages wired down:")? + pages("Pages occupied by compressor:")?) * page)
}

#[cfg(any(target_os = "macos", test))]
fn ioreg_gpu(text: &str) -> Option<f32> {
    let of = |rest: &str| rest.trim_start_matches('=').split(|c: char| !c.is_ascii_digit()).next()?.parse::<f32>().ok();
    text.split("\"Device Utilization %\"").skip(1).filter_map(of).reduce(f32::max).map(|p| (p / 100.0).min(1.0))
}

#[cfg(any(windows, test))]
fn engine(name: &str) -> Option<(u32, String)> {
    let (pid, engine) = name.strip_prefix("pid_")?.split_once('_')?;
    Some((pid.parse().ok()?, engine.into()))
}

#[cfg(unix)]
#[derive(Default)]
struct Source;

#[cfg(unix)]
fn home_disk() -> Option<[u64; 2]> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(std::env::home_dir()?.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    let size = |blocks: u64, s: &libc::statvfs| blocks * s.f_frsize as u64;
    (unsafe { libc::statvfs(path.as_ptr(), &mut s) } == 0).then(|| [size((s.f_blocks as u64).saturating_sub(s.f_bavail as u64), &s), size(s.f_blocks as u64, &s)])
}

#[cfg(target_os = "linux")]
impl Source {
    fn read(&mut self, detailed: bool) -> Raw {
        let text = |p: String| std::fs::read_to_string(p).ok();
        let (stat, info) = (text("/proc/stat".into()).unwrap_or_default(), text("/proc/meminfo".into()).unwrap_or_default());
        let (ticks, page) = unsafe { (libc::sysconf(libc::_SC_CLK_TCK).max(1) as f64, libc::sysconf(libc::_SC_PAGESIZE).max(1) as u64) };
        let boot = field(&stat, "btime").unwrap_or(0) as f64;
        let pids = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok());
        let procs = pids.filter_map(|pid| {
            let io = text(format!("/proc/{pid}/io")).and_then(|t| Some(field(&t, "read_bytes")? + field(&t, "write_bytes")?));
            Some(Proc { io, ..proc_stat(&text(format!("/proc/{pid}/stat"))?, ticks, page, boot)? })
        });
        let cards = std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten();
        let gpu = cards.filter_map(|c| std::fs::read_to_string(c.path().join("device/gpu_busy_percent")).ok()?.trim().parse::<f32>().ok()).reduce(f32::max);
        let memory = field(&info, "MemTotal").zip(field(&info, "MemAvailable")).map(|(all, free)| [all.saturating_sub(free) * 1024, all * 1024]);
        Raw { at: Instant::now(), procs: procs.collect(), busy: cpu_line(&stat), memory, disk: home_disk(), gpu: gpu.map(whole), extra: detailed.then(|| extra::read(&stat, &info)) }
    }
}

#[cfg(unix)]
fn whole(percent: f32) -> Vec<(u32, String, f32)> {
    vec![(0, String::new(), (percent / 100.0).min(1.0))]
}

#[cfg(target_os = "macos")]
impl Source {
    fn read(&mut self, detailed: bool) -> Raw {
        let run = |cmd: &str, args: &[&str]| std::process::Command::new(cmd).args(args).stderr(std::process::Stdio::null()).output().map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned());
        let epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        let procs = run("ps", &["-axo", "pid=,ppid=,etime=,time=,rss="]).lines().filter_map(|l| ps_line(l, epoch)).collect();
        let at = Instant::now();
        let all = run("sysctl", &["-n", "hw.memsize"]).trim().parse::<u64>().ok();
        let memory = vm_stat(&run("vm_stat", &[])).zip(all).map(|(used, all)| [used.min(all), all]);
        let ioreg = run("ioreg", &["-r", "-d", "1", "-w", "0", "-c", "IOAccelerator"]);
        let gpu = ioreg_gpu(&ioreg).map(|g| whole(g * 100.0));
        Raw { at, procs, busy: None, memory, disk: home_disk(), gpu, extra: detailed.then(|| extra::read(run, &ioreg, epoch)) }
    }
}

#[cfg(windows)]
use win::Source;

#[cfg(windows)]
mod win {
    use super::extra::More;
    use super::{Proc, Raw, engine};
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::Performance::{PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW};
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::{GetProcessIoCounters, GetProcessTimes, GetSystemTimes, IO_COUNTERS, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::core::PCWSTR;
    use windows_sys::w;

    const EPOCH: f64 = 11_644_473_600.0;
    const PDH_FMT_NOCAP100: u32 = 0x8000;

    #[derive(Default)]
    pub struct Source {
        gpu: Option<Option<Counters<1>>>,
        more: Option<More>,
    }

    pub struct Counters<const N: usize>(PDH_HQUERY, [PDH_HCOUNTER; N]);

    impl<const N: usize> Drop for Counters<N> {
        fn drop(&mut self) {
            unsafe { PdhCloseQuery(self.0) };
        }
    }

    impl<const N: usize> Counters<N> {
        pub fn open(paths: [PCWSTR; N]) -> Option<Self> {
            let mut c = Counters(std::ptr::null_mut(), [std::ptr::null_mut(); N]);
            unsafe {
                if PdhOpenQueryW(std::ptr::null(), 0, &mut c.0) != 0 {
                    return None;
                }
                let mut added = false;
                for (path, at) in paths.iter().zip(&mut c.1) {
                    added |= PdhAddEnglishCounterW(c.0, *path, 0, at) == 0;
                }
                added.then_some(c)
            }
        }

        pub fn collect(&self) -> bool {
            unsafe { PdhCollectQueryData(self.0) == 0 }
        }

        pub fn read(&self, i: usize) -> Option<Vec<(String, f64)>> {
            let counter = self.1[i];
            unsafe {
                let (mut bytes, mut count) = (0, 0);
                if counter.is_null() || PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE | PDH_FMT_NOCAP100, &mut bytes, &mut count, std::ptr::null_mut()) != PDH_MORE_DATA {
                    return None;
                }
                let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); bytes as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1];
                if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE | PDH_FMT_NOCAP100, &mut bytes, &mut count, items.as_mut_ptr()) != 0 {
                    return None;
                }
                let used = items[..count as usize].iter().filter(|i| i.FmtValue.CStatus <= 1).map(|i| {
                    let len = (0..).take_while(|&n| *i.szName.add(n) != 0).count();
                    (String::from_utf16_lossy(std::slice::from_raw_parts(i.szName, len)), i.FmtValue.Anonymous.doubleValue)
                });
                Some(used.collect())
            }
        }
    }

    pub fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn engines(c: &Counters<1>) -> Option<Vec<(u32, String, f32)>> {
        let all = if c.collect() { c.read(0)? } else { return None };
        Some(all.into_iter().filter_map(|(name, used)| engine(&name).map(|(pid, engine)| (pid, engine, (used / 100.0) as f32))).collect())
    }

    fn secs(t: FILETIME) -> f64 {
        (((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64) as f64 / 1e7
    }

    fn process(pid: u32, parent: u32) -> Option<Proc> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let [mut born, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
            let (mut memory, mut io) = (PROCESS_MEMORY_COUNTERS::default(), IO_COUNTERS::default());
            let timed = GetProcessTimes(handle, &mut born, &mut ended, &mut kernel, &mut user) != 0;
            K32GetProcessMemoryInfo(handle, &mut memory, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
            let counted = GetProcessIoCounters(handle, &mut io) != 0;
            CloseHandle(handle);
            timed.then(|| Proc { pid, parent, born: secs(born) - EPOCH, cpu: secs(kernel) + secs(user), memory: memory.WorkingSetSize as u64, io: counted.then(|| io.ReadTransferCount + io.WriteTransferCount) })
        }
    }

    fn processes() -> Vec<Proc> {
        let mut found = Vec::new();
        unsafe {
            let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if list == INVALID_HANDLE_VALUE {
                return found;
            }
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(list, &mut e) != 0;
            while more {
                found.extend(process(e.th32ProcessID, e.th32ParentProcessID));
                more = Process32NextW(list, &mut e) != 0;
            }
            CloseHandle(list);
        }
        found
    }

    impl Source {
        pub fn read(&mut self, detailed: bool) -> Raw {
            let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
            let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            let (mut free, mut all) = (0, 0);
            let home: Vec<u16> = wide(&std::env::home_dir().unwrap_or_default().to_string_lossy());
            let (timed, sized, room) = unsafe { (GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0, GlobalMemoryStatusEx(&mut memory) != 0, GetDiskFreeSpaceExW(home.as_ptr(), std::ptr::null_mut(), &mut all, &mut free) != 0) };
            let whole = secs(kernel) + secs(user);
            if !detailed {
                self.more = None;
            }
            Raw {
                at: Instant::now(),
                procs: processes(),
                busy: timed.then(|| [whole - secs(idle), whole]),
                memory: sized.then(|| [memory.ullTotalPhys - memory.ullAvailPhys, memory.ullTotalPhys]),
                disk: room.then(|| [all - free, all]),
                gpu: self.gpu.get_or_insert_with(|| Counters::open([w!("\\GPU Engine(*)\\Utilization Percentage")])).as_ref().and_then(engines),
                extra: detailed.then(|| self.more.get_or_insert_default().read(sized.then_some(&memory))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, parent: u32, born: f64, cpu: f64, io: u64) -> Proc {
        Proc { pid, parent, born, cpu, memory: 100, io: Some(io) }
    }

    fn root(id: &str, pid: u32) -> Root {
        Root { id: id.into(), pid, by: f64::MAX }
    }

    fn raw(at: Instant, procs: Vec<Proc>) -> Raw {
        Raw { at, procs, busy: None, memory: None, disk: None, gpu: None, extra: None }
    }

    #[test]
    fn a_process_belongs_to_the_nearest_chat_above_it_and_a_reused_pid_is_no_parent() {
        let procs = [proc(1, 0, 1.0, 0.0, 0), proc(10, 1, 5.0, 0.0, 0), proc(11, 10, 6.0, 0.0, 0), proc(20, 11, 7.0, 0.0, 0), proc(21, 20, 8.0, 0.0, 0), proc(30, 10, 2.0, 0.0, 0), proc(40, 41, 3.0, 0.0, 0), proc(41, 40, 3.0, 0.0, 0)];
        let owned = owners(&procs, &[root("a", 10), root("b", 20)]);
        let of = |pid: u32| owned.get(&pid).map(String::as_str);
        assert_eq!([of(10), of(11), of(20), of(21)], [Some("a"), Some("a"), Some("b"), Some("b")], "a chat that another chat started counts once, as its own");
        assert_eq!([of(1), of(30), of(40)], [None; 3], "older than its parent, or in a loop");
        let late = Root { by: 100.0, ..root("c", 50) };
        assert!(owners(&[proc(50, 1, 200.0, 0.0, 0)], &[late]).is_empty(), "the session's process ended and its pid went to a newer one");
    }

    #[test]
    fn rates_come_from_the_time_between_two_reads() {
        let start = Instant::now();
        let old = raw(start, vec![proc(10, 1, 5.0, 4.0, 1000), proc(12, 10, 6.0, 9.0, 9000)]);
        let mut now = raw(start + Duration::from_secs(2), vec![proc(10, 1, 5.0, 6.0, 5000), proc(12, 10, 50.0, 1.0, 2000), proc(90, 1, 1.0, 1.0, 0)]);
        now.gpu = Some(vec![(10, "3d".into(), 0.2), (12, "3d".into(), 0.3), (90, "3d".into(), 0.25), (90, "copy".into(), 0.1)]);
        let s = measure(Some(&old), &now, &[root("a", 10), root("gone", 77)], 4.0);
        let gpu = s.chats[0].gpu.unwrap();
        assert_eq!(s.chats, [Use { id: "a".into(), processes: 2, cpu: 0.375, memory: 200, disk: Some(3000), gpu: Some(gpu) }], "2 s and 1 s of processor over 2 s on 4 cores; a new process with an old pid counts from zero");
        assert!((gpu - 0.5).abs() < 1e-6 && (s.totals.gpu.unwrap() - 0.75).abs() < 1e-6, "the busiest engine, as Task Manager shows it");
        assert!(s.ready && s.totals.memory.is_none());
        (now.busy, now.at) = (Some([30.0, 200.0]), start + Duration::from_secs(2));
        assert_eq!(measure(Some(&Raw { busy: Some([10.0, 100.0]), ..raw(start, Vec::new()) }), &now, &[], 4.0).totals.cpu, Some(0.2));
        let first = measure(None, &now, &[root("a", 10)], 4.0);
        assert!(!first.ready && first.totals.cpu.is_none() && first.chats[0].memory == 200, "memory is known at once, rates are not");
    }

    #[test]
    fn what_linux_and_macos_print_is_read() {
        let p = proc_stat("42 (a (b) c) S 7 42 42 0 -1 4194304 1 0 0 0 150 50 0 0 20 0 1 0 3000 1000000 25 184", 100.0, 4096, 1000.0).unwrap();
        assert_eq!((p.pid, p.parent, p.born, p.cpu, p.memory), (42, 7, 1030.0, 2.0, 102_400));
        assert_eq!(cpu_line("cpu  10 0 20 60 10 0 0 0 5 0\ncpu0 1 1\n"), Some([30.0, 100.0]), "waiting for the disk is idle, and guest time is not counted twice");
        assert_eq!((field("MemTotal:  16 kB\nMemAvailable: 4 kB\n", "MemAvailable"), field("ctxt 1\nbtime 99\n", "btime"), field("x: 1", "y")), (Some(4), Some(99), None));
        assert_eq!([clock("0:01.50"), clock("01:02:03"), clock("2-00:00:10"), clock("?")], [Some(1.5), Some(3723.0), Some(172_810.0), None]);
        let p = ps_line("  501     1    01:00   0:02.50   2048", 100.0).unwrap();
        assert_eq!((p.pid, p.parent, p.born, p.cpu, p.memory), (501, 1, 40.0, 2.5, 2_097_152));
        let vm = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:   5.\nPages active:  10.\nPages wired down:   3.\nPages occupied by compressor: 2.\n";
        assert_eq!(vm_stat(vm), Some(15 * 16384));
        assert_eq!((ioreg_gpu(r#""PerformanceStatistics" = {"Device Utilization %"=37,"Tiler Utilization %"=99}"#), ioreg_gpu("")), (Some(0.37), None));
        assert_eq!(engine("pid_1234_luid_0x0_0x1_phys_0_eng_3_engtype_Copy"), Some((1234, "luid_0x0_0x1_phys_0_eng_3_engtype_Copy".into())));
    }

    #[test]
    fn this_computer_answers_with_this_process() {
        let mut source = Source::default();
        let old = source.read(true);
        std::thread::sleep(Duration::from_millis(50));
        let s = measure(Some(&old), &source.read(true), &[root("me", std::process::id())], 1.0);
        assert!(s.chats.len() == 1 && s.chats[0].memory > 0 && s.chats[0].processes > 0, "{s:?}");
        let sane = |v: Option<[u64; 2]>| v.is_some_and(|[used, all]| used > 0 && used <= all);
        assert!(sane(s.totals.memory) && sane(s.totals.disk) && s.totals.cpu.is_some(), "{s:?}");
        assert!(s.details.as_ref().is_some_and(|d| !d.more[0].is_empty()), "{s:?}");
        assert!(measure(Some(&old), &source.read(false), &[], 1.0).details.is_none());
    }
}
