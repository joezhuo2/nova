use super::{Raw, busiest};
use crate::artifacts::size;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub cores: Vec<f32>,
    pub rows: Vec<(String, String)>,
    pub more: [Vec<(String, String)>; 4],
}

#[derive(Clone, Debug, Default)]
pub(super) struct Gpu {
    pub name: String,
    pub key: String,
    pub load: Option<f32>,
    pub memory: Option<[u64; 2]>,
    pub shared: Option<u64>,
    pub clock: Option<f64>,
    pub heat: Option<f64>,
    pub watts: Option<f64>,
    pub power: Option<f64>,
    pub fan: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Extra {
    pub chip: String,
    pub cores: Vec<[f64; 2]>,
    pub clock: Option<f64>,
    pub heat: Option<f64>,
    pub watts: Option<f64>,
    pub load: Option<String>,
    pub sticks: Option<(&'static str, u32)>,
    pub swap: Option<[u64; 2]>,
    pub disk: Option<[u64; 2]>,
    pub disk_busy: Option<[f64; 2]>,
    pub disk_heat: Option<f64>,
    pub net: Option<[u64; 2]>,
    pub gpus: Vec<Gpu>,
    pub fans: Vec<u32>,
    pub battery: Option<(bool, f64)>,
    pub up: Option<u64>,
}

const SWAP: &str = if cfg!(windows) { "Committed" } else { "Swap" };

fn clock(mhz: f64) -> String {
    if mhz >= 1000.0 { format!("{:.1} GHz", mhz / 1000.0) } else { format!("{mhz:.0} MHz") }
}

fn heat(c: f64) -> String {
    format!("{c:.0} °C")
}

fn watts(w: f64) -> String {
    if w < 10.0 { format!("{w:.1} W") } else { format!("{w:.0} W") }
}

fn plain(name: &str) -> String {
    let mut name = name.replace("(R)", "").replace("(TM)", "").replace("(tm)", "");
    for word in ["NVIDIA ", "GeForce ", "AMD ", " Laptop GPU", " Graphics"] {
        name = name.replace(word, if word.starts_with(' ') { "" } else { " " });
    }
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn share(was: Option<[f64; 2]>, now: Option<[f64; 2]>) -> Option<f32> {
    let ([was, all_was], [is, all]) = (was?, now?);
    (all > all_was).then(|| ((is - was) / (all - all_was)).clamp(0.0, 1.0) as f32)
}

pub(super) fn details(before: Option<&Raw>, now: &Raw) -> Option<Details> {
    let (old, x) = (before?.extra.as_ref()?, now.extra.as_ref()?);
    let secs = now.at.duration_since(before?.at).as_secs_f64();
    let rate = |was: Option<[u64; 2]>, is: Option<[u64; 2]>| {
        let (was, is) = (was?, is?);
        (secs > 0.0).then(|| [0, 1].map(|i| format!("{}/s", size((is[i].saturating_sub(was[i]) as f64 / secs) as u64))))
    };
    let mut d = Details::default();
    if old.cores.len() == x.cores.len() {
        d.cores = old.cores.iter().zip(&x.cores).filter_map(|(was, is)| share(Some(*was), Some(*is))).collect();
    }
    let mut row = |name: &str, parts: Vec<Option<String>>| {
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        if !parts.is_empty() {
            d.rows.push((name.into(), parts.join(" · ")));
        }
    };
    row("Processor", vec![x.clock.map(clock), x.heat.map(heat), x.watts.map(watts)]);
    for g in &x.gpus {
        let power = g.watts.map(watts).or(g.power.map(|p| format!("{p:.0}% power")));
        row(&g.name, vec![g.clock.map(clock), g.heat.map(heat), power, g.fan.map(|f| format!("{f} rpm"))]);
    }
    let moved = rate(old.disk, x.disk).map(|[read, write]| format!("{read} read · {write} write"));
    row("Disk", vec![moved, x.disk_heat.map(heat)]);
    row("Network", vec![rate(old.net, x.net).map(|[down, up]| format!("{down} down · {up} up"))]);
    row("Fans", vec![(!x.fans.is_empty()).then(|| format!("{} rpm", x.fans.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")))]);
    row("Battery", vec![x.battery.map(|(charging, w)| format!("{} {}", if charging { "Charging at" } else { "Giving" }, watts(w)))]);

    let mut tell = |ring: usize, name: &str, value: Option<String>| {
        if let Some(v) = value.filter(|v| !v.is_empty()) {
            d.more[ring].push((name.into(), v));
        }
    };
    tell(0, "Model", Some(x.chip.clone()));
    tell(0, "Processes", (!now.procs.is_empty()).then(|| now.procs.len().to_string()));
    tell(0, "Load average", x.load.clone());
    tell(0, "Running for", x.up.map(crate::ui::inspect::ago));
    tell(1, "Type", x.sticks.map(|s| s.0.to_string()));
    tell(1, "Speed", x.sticks.map(|s| format!("{} MT/s", s.1)));
    tell(1, SWAP, x.swap.filter(|s| s[1] > 0).map(|[used, all]| format!("{} of {}", size(used), size(all))));
    tell(2, "Busy", share(old.disk_busy, x.disk_busy).map(|s| format!("{:.0}% of the time", s * 100.0)));
    for g in &x.gpus {
        let load = g.load.or_else(|| now.gpu.as_ref().filter(|_| !g.key.is_empty()).map(|all| busiest(all.iter().filter(|e| e.1.to_ascii_lowercase().starts_with(&g.key)))));
        let memory = g.memory.map(|[used, all]| if all > 0 { format!("{} of {}", size(used), size(all)) } else { size(used) });
        let shared = g.shared.filter(|&s| s >= 1 << 20).map(|s| format!("{} shared", size(s)));
        tell(3, &g.name, Some([load.map(|l| format!("{:.0}%", l * 100.0)), memory, shared].into_iter().flatten().collect::<Vec<_>>().join(" · ")));
    }
    Some(d)
}

#[cfg(any(windows, test))]
fn sticks(table: &[u8]) -> Option<(&'static str, u32)> {
    let word = |at: &[u8], i: usize| Some(u16::from_le_bytes([*at.get(i)?, *at.get(i + 1)?]));
    let mut at = table;
    while at.len() >= 4 && at[1] >= 4 {
        let (kind, len) = (at[0], at[1] as usize);
        let own = at.get(..len)?;
        if kind == 17 && word(own, 0x0c).is_some_and(|s| s != 0) {
            let speed = match word(own, 0x20)? {
                0xffff => u32::from_le_bytes(own.get(0x58..0x5c)?.try_into().ok()?),
                s => s as u32,
            };
            let name = match own.get(0x12)? {
                0x18 => "DDR3",
                0x1a => "DDR4",
                0x1d => "LPDDR3",
                0x1e => "LPDDR4",
                0x22 => "DDR5",
                0x23 => "LPDDR5",
                _ => "",
            };
            return (speed > 0).then_some((name, speed));
        }
        let end = at[len..].windows(2).position(|w| w == [0, 0])?;
        at = &at[len + end + 2..];
    }
    None
}

#[cfg(target_os = "linux")]
fn per_core(stat: &str) -> Vec<[f64; 2]> {
    stat.lines().filter(|l| l.starts_with("cpu") && !l.starts_with("cpu ")).filter_map(|l| super::cpu_line(&format!("cpu {}", l.split_once(' ')?.1))).collect()
}

#[cfg(any(target_os = "linux", test))]
fn disk_line(text: &str, major: u32, minor: u32) -> Option<([u64; 2], f64)> {
    text.lines().find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        let n = |i: usize| f.get(i)?.parse::<u64>().ok();
        (n(0)? == major as u64 && n(1)? == minor as u64).then(|| Some(([n(5)? * 512, n(9)? * 512], n(12)? as f64 / 1000.0)))?
    })
}

#[cfg(any(target_os = "linux", test))]
fn net_lines(text: &str, real: impl Fn(&str) -> bool) -> Option<[u64; 2]> {
    let one = |l: &str| {
        let (name, rest) = l.split_once(':')?;
        let n: Vec<u64> = rest.split_whitespace().filter_map(|n| n.parse().ok()).collect();
        real(name.trim()).then_some([*n.first()?, *n.get(8)?])
    };
    text.lines().filter_map(one).reduce(|a, b| [a[0] + b[0], a[1] + b[1]])
}

#[cfg(target_os = "linux")]
pub(super) fn read(stat: &str, info: &str) -> Extra {
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    let text = |p: &Path| std::fs::read_to_string(p).ok().map(|t| t.trim().to_string());
    let num = |p: PathBuf| text(&p)?.parse::<f64>().ok();
    let over = |p: PathBuf| num(p).filter(|&n| n > 0.0);
    let list = |dir: &str| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let cpu = text(Path::new("/proc/cpuinfo")).unwrap_or_default();
    let after = |name: &'static str| cpu.lines().filter(move |l| l.starts_with(name)).filter_map(|l| Some(l.split_once(':')?.1.trim().to_string()));
    let clocks: Vec<f64> = after("cpu MHz").filter_map(|m| m.parse().ok()).collect();
    let sensors: Vec<(String, PathBuf)> = list("/sys/class/hwmon").into_iter().filter_map(|p| Some((text(&p.join("name"))?, p))).collect();
    let heats = |names: &[&str]| sensors.iter().filter(|s| names.contains(&s.0.as_str())).filter_map(|s| Some(over(s.1.join("temp1_input"))? / 1000.0)).collect::<Vec<f64>>();
    let disks = heats(&["nvme", "drivetemp"]);
    let cards = list("/sys/class/drm").into_iter().filter(|p| p.file_name().and_then(|n| n.to_str()?.strip_prefix("card")).is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())));
    let gpus = cards.map(|card| {
        let device = card.join("device");
        let own = std::fs::read_dir(device.join("hwmon")).ok().and_then(|mut d| Some(d.next()?.ok()?.path())).unwrap_or_default();
        let name = match text(&device.join("vendor")).as_deref() {
            Some("0x1002") => "AMD graphics",
            Some("0x8086") => "Intel graphics",
            Some("0x10de") => "NVIDIA graphics",
            _ => "Graphics",
        };
        Gpu {
            name: name.into(),
            load: num(device.join("gpu_busy_percent")).map(|p| (p / 100.0).min(1.0) as f32),
            memory: num(device.join("mem_info_vram_used")).zip(num(device.join("mem_info_vram_total"))).map(|(used, all)| [used as u64, all as u64]),
            clock: over(own.join("freq1_input")).map(|hz| hz / 1e6).or(over(card.join("gt_act_freq_mhz"))),
            heat: over(own.join("temp1_input")).map(|t| t / 1000.0),
            watts: over(own.join("power1_average")).map(|w| w / 1e6),
            fan: over(own.join("fan1_input")).map(|f| f as u32),
            ..Gpu::default()
        }
    });
    let gpus: Vec<Gpu> = gpus.collect();
    let fans = sensors.iter().filter(|s| s.0 != "amdgpu").flat_map(|s| (1..=8).filter_map(|i| over(s.1.join(format!("fan{i}_input"))))).map(|f| f as u32).collect();
    let up = text(Path::new("/proc/uptime")).and_then(|t| t.split(' ').next()?.parse::<f64>().ok());
    let home = std::env::home_dir().and_then(|h| h.metadata().ok()).map(|m| (libc::major(m.dev()), libc::minor(m.dev())));
    let disk = home.zip(text(Path::new("/proc/diskstats"))).and_then(|((major, minor), t)| disk_line(&t, major, minor));
    let battery = list("/sys/class/power_supply").into_iter().find_map(|p| {
        let charging = match text(&p.join("status"))?.as_str() {
            "Charging" => true,
            "Discharging" => false,
            _ => return None,
        };
        let watts = over(p.join("power_now")).map(|w| w / 1e6).or_else(|| Some(over(p.join("current_now"))? * over(p.join("voltage_now"))? / 1e12))?;
        Some((charging, watts))
    });
    let kb = |name: &str| super::field(info, name).map(|k| k * 1024);
    Extra {
        chip: after("model name").next().map_or(String::new(), |n| plain(&n)),
        cores: per_core(stat),
        clock: (!clocks.is_empty()).then(|| clocks.iter().sum::<f64>() / clocks.len() as f64),
        heat: heats(&["k10temp", "coretemp", "zenpower", "cpu_thermal"]).into_iter().reduce(f64::max),
        load: text(Path::new("/proc/loadavg")).map(|t| t.split(' ').take(3).collect::<Vec<_>>().join("  ")),
        swap: kb("SwapTotal").zip(kb("SwapFree")).map(|(all, free)| [all.saturating_sub(free), all]),
        disk: disk.map(|d| d.0),
        disk_busy: disk.zip(up).map(|(d, up)| [d.1, up]),
        disk_heat: disks.first().copied().filter(|_| disks.len() == 1),
        net: text(Path::new("/proc/net/dev")).and_then(|t| net_lines(&t, |n| Path::new("/sys/class/net").join(n).join("device").exists())),
        gpus,
        fans,
        battery,
        up: up.map(|u| u as u64),
        ..Extra::default()
    }
}

#[cfg(any(target_os = "macos", test))]
fn swap_usage(text: &str) -> Option<[u64; 2]> {
    let of = |name: &str| Some((text.split_once(name)?.1.trim_start_matches([' ', '=']).split('M').next()?.trim().parse::<f64>().ok()? * 1048576.0) as u64);
    Some([of("used")?, of("total")?])
}

#[cfg(any(target_os = "macos", test))]
fn net_stat(text: &str) -> Option<[u64; 2]> {
    let one = |l: &str| {
        let f: Vec<&str> = l.split_whitespace().collect();
        let n = |back: usize| f.get(f.len().checked_sub(back)?)?.parse::<u64>().ok();
        (f.first()?.starts_with("en") && f.get(2)?.starts_with("<Link")).then(|| Some([n(5)?, n(2)?]))?
    };
    text.lines().filter_map(one).reduce(|a, b| [a[0] + b[0], a[1] + b[1]])
}

#[cfg(target_os = "macos")]
pub(super) fn read(run: impl Fn(&str, &[&str]) -> String, ioreg: &str, epoch: f64) -> Extra {
    let after = |text: &str, name: &str| text.split_once(name)?.1.trim_start_matches([' ', '=']).split(|c: char| !c.is_ascii_digit()).next()?.parse::<u64>().ok();
    let value = |name: &str| run("sysctl", &["-n", name]).trim().to_string();
    let load = value("vm.loadavg").trim_matches(['{', '}', ' ']).split_whitespace().collect::<Vec<_>>().join("  ");
    let memory = after(ioreg, "\"In use system memory\"");
    let load_of = super::ioreg_gpu(ioreg);
    Extra {
        chip: value("machdep.cpu.brand_string"),
        load: Some(load),
        swap: swap_usage(&value("vm.swapusage")),
        net: net_stat(&run("netstat", &["-ibn"])),
        gpus: if memory.is_some() || load_of.is_some() { vec![Gpu { name: "Graphics".into(), load: load_of, memory: memory.map(|m| [m, 0]), ..Gpu::default() }] } else { Vec::new() },
        up: after(&value("kern.boottime"), "sec").map(|t| (epoch as u64).saturating_sub(t)),
        ..Extra::default()
    }
}

#[cfg(windows)]
pub(super) use win::More;

#[cfg(windows)]
mod win {
    use super::super::win::{Counters, wide};
    use super::{Extra, Gpu, plain, sticks};
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use windows_sys::Wdk::Graphics::Direct3D::*;
    use windows_sys::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessorPerformanceInformation};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_PROPERTY_QUERY, STORAGE_TEMPERATURE_DATA_DESCRIPTOR, StorageDeviceTemperatureProperty};
    use windows_sys::Win32::System::Power::{CallNtPowerInformation, SYSTEM_BATTERY_STATE, SystemBatteryState};
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows_sys::Win32::System::SystemInformation::{GetSystemFirmwareTable, GetTickCount64, MEMORYSTATUSEX};
    use windows_sys::Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION;
    use windows_sys::w;

    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;
    const RENDERS: u32 = 1;
    const SOFTWARE: u32 = 4;
    const UNKNOWN_RATE: u32 = 0x8000_0000;

    struct Card {
        handle: u32,
        name: String,
        key: String,
        room: u64,
    }

    pub struct More {
        counters: Option<Counters<5>>,
        chip: String,
        sticks: Option<(&'static str, u32)>,
        drive: HANDLE,
        cards: Vec<Card>,
    }

    impl Drop for More {
        fn drop(&mut self) {
            unsafe {
                if self.drive != INVALID_HANDLE_VALUE {
                    CloseHandle(self.drive);
                }
                self.cards.iter().for_each(|c| _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: c.handle }));
            }
        }
    }

    fn ask<T: Default>(adapter: u32, kind: KMTQUERYADAPTERINFOTYPE) -> Option<T> {
        let mut out = T::default();
        let mut q = D3DKMT_QUERYADAPTERINFO { hAdapter: adapter, Type: kind, pPrivateDriverData: &mut out as *mut T as _, PrivateDriverDataSize: size_of::<T>() as u32 };
        (unsafe { D3DKMTQueryAdapterInfo(&mut q) } == 0).then_some(out)
    }

    fn cards() -> Vec<Card> {
        let mut all = D3DKMT_ENUMADAPTERS2 { NumAdapters: 0, pAdapters: null_mut() };
        if unsafe { D3DKMTEnumAdapters2(&mut all) } != 0 {
            return Vec::new();
        }
        let mut found = vec![D3DKMT_ADAPTERINFO::default(); all.NumAdapters as usize];
        all.pAdapters = found.as_mut_ptr();
        if unsafe { D3DKMTEnumAdapters2(&mut all) } != 0 {
            return Vec::new();
        }
        found.truncate(all.NumAdapters as usize);
        let one = |a: D3DKMT_ADAPTERINFO| {
            let named = ask::<u32>(a.hAdapter, KMTQAITYPE_ADAPTERTYPE).filter(|t| t & (RENDERS | SOFTWARE) == RENDERS).and_then(|_| ask::<D3DKMT_ADAPTERREGISTRYINFO>(a.hAdapter, KMTQAITYPE_ADAPTERREGISTRYINFO));
            let Some(info) = named else {
                unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: a.hAdapter }) };
                return None;
            };
            let name = info.AdapterString;
            let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            let room = ask::<D3DKMT_SEGMENTSIZEINFO>(a.hAdapter, KMTQAITYPE_GETSEGMENTSIZE).map_or(0, |s| s.DedicatedVideoMemorySize);
            Some(Card { handle: a.hAdapter, name: plain(&String::from_utf16_lossy(&name[..len])), key: format!("luid_0x{:08x}_0x{:08x}_", a.AdapterLuid.HighPart, a.AdapterLuid.LowPart), room })
        };
        found.into_iter().filter_map(one).collect()
    }

    fn control<Q, T: Default>(drive: HANDLE, code: u32, query: Option<&Q>) -> Option<T> {
        let (mut out, mut got) = (T::default(), 0);
        let (at, len) = query.map_or((null(), 0), |q| (q as *const Q as *const c_void, size_of::<Q>() as u32));
        (unsafe { DeviceIoControl(drive, code, at, len, &mut out as *mut T as _, size_of::<T>() as u32, &mut got, null_mut()) } != 0).then_some(out)
    }

    fn chip() -> String {
        let mut text = [0u16; 128];
        let mut bytes = size_of_val(&text) as u32;
        let found = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"), w!("ProcessorNameString"), RRF_RT_REG_SZ, null_mut(), text.as_mut_ptr() as _, &mut bytes) == 0 };
        let len = text.iter().position(|&c| c == 0).unwrap_or(0);
        if found { plain(&String::from_utf16_lossy(&text[..len])) } else { String::new() }
    }

    fn memory_table() -> Vec<u8> {
        let provider = u32::from_be_bytes(*b"RSMB");
        unsafe {
            let mut table = vec![0; GetSystemFirmwareTable(provider, 0, null_mut(), 0) as usize];
            let len = GetSystemFirmwareTable(provider, 0, table.as_mut_ptr(), table.len() as u32) as usize;
            table.truncate(len);
            table.drain(..8.min(table.len()));
            table
        }
    }

    fn cores() -> Vec<[f64; 2]> {
        let mut all = vec![SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION::default(); 256];
        let mut got = 0;
        let bytes = (all.len() * size_of::<SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION>()) as u32;
        if unsafe { NtQuerySystemInformation(SystemProcessorPerformanceInformation, all.as_mut_ptr() as _, bytes, &mut got) } != 0 {
            return Vec::new();
        }
        all.truncate(got as usize / size_of::<SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION>());
        all.iter().map(|c| [(c.KernelTime + c.UserTime - c.IdleTime) as f64, (c.KernelTime + c.UserTime) as f64]).collect()
    }

    fn network() -> Option<[u64; 2]> {
        unsafe {
            let mut table = null_mut();
            if GetIfTable2(&mut table) != 0 {
                return None;
            }
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            let real = rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & (HARDWARE | FILTER) == HARDWARE);
            let sum = real.map(|r| [r.InOctets, r.OutOctets]).reduce(|a, b| [a[0] + b[0], a[1] + b[1]]);
            FreeMibTable(table as _);
            sum
        }
    }

    fn battery() -> Option<(bool, f64)> {
        let mut b = SYSTEM_BATTERY_STATE::default();
        let read = unsafe { CallNtPowerInformation(SystemBatteryState, null(), 0, &mut b as *mut _ as _, size_of::<SYSTEM_BATTERY_STATE>() as u32) } == 0;
        (read && b.BatteryPresent && b.Rate != 0 && b.Rate != UNKNOWN_RATE && b.Charging != b.Discharging).then(|| (b.Charging, (b.Rate as i32).unsigned_abs() as f64 / 1000.0))
    }

    impl Default for More {
        fn default() -> Self {
            let home = std::env::home_dir().and_then(|h| h.to_str()?.get(..2).map(str::to_string)).filter(|h| h.ends_with(':'));
            let open = |home: String| unsafe { CreateFileW(wide(&format!("\\\\.\\{home}")).as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut()) };
            let paths = [
                w!("\\Processor Information(_Total)\\Processor Frequency"),
                w!("\\Processor Information(_Total)\\% Processor Performance"),
                w!("\\Energy Meter(*)\\Power"),
                w!("\\GPU Adapter Memory(*)\\Dedicated Usage"),
                w!("\\GPU Adapter Memory(*)\\Shared Usage"),
            ];
            More { counters: Counters::open(paths), chip: chip(), sticks: sticks(&memory_table()), drive: home.map_or(INVALID_HANDLE_VALUE, open), cards: cards() }
        }
    }

    impl More {
        pub fn read(&self, memory: Option<&MEMORYSTATUSEX>) -> Extra {
            let counted = self.counters.as_ref().filter(|c| c.collect());
            let all = |i: usize| counted.and_then(|c| c.read(i)).unwrap_or_default();
            let one = |i: usize| all(i).first().map(|v| v.1).filter(|&v| v > 0.0);
            let (dedicated, shared) = (all(3), all(4));
            let of = |list: &[(String, f64)], key: &str| list.iter().filter(|i| i.0.to_ascii_lowercase().starts_with(key)).map(|i| i.1 as u64).reduce(|a, b| a + b);
            let gpus = self.cards.iter().map(|c| {
                let perf = ask::<D3DKMT_ADAPTER_PERFDATA>(c.handle, KMTQAITYPE_ADAPTERPERFDATA).unwrap_or_default();
                let node = ask::<D3DKMT_NODE_PERFDATA>(c.handle, KMTQAITYPE_NODEPERFDATA).unwrap_or_default();
                let over = |v: f64| (v > 0.0).then_some(v);
                Gpu {
                    name: c.name.clone(),
                    key: c.key.clone(),
                    memory: of(&dedicated, &c.key).map(|used| [used, c.room]),
                    shared: of(&shared, &c.key),
                    clock: over(node.Frequency as f64 / 1e6),
                    heat: over(perf.Temperature as f64 / 10.0),
                    power: over(perf.Power as f64 / 10.0),
                    fan: (perf.FanRPM > 0).then_some(perf.FanRPM),
                    ..Gpu::default()
                }
            });
            let drive = (self.drive != INVALID_HANDLE_VALUE).then_some(self.drive);
            let disk = drive.and_then(|d| control::<(), DISK_PERFORMANCE>(d, IOCTL_DISK_PERFORMANCE, None));
            let warm = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceTemperatureProperty, ..Default::default() };
            let heat = drive.and_then(|d| control::<_, STORAGE_TEMPERATURE_DATA_DESCRIPTOR>(d, IOCTL_STORAGE_QUERY_PROPERTY, Some(&warm))).filter(|t| t.InfoCount > 0).map(|t| t.TemperatureInfo[0].Temperature as f64);
            Extra {
                chip: self.chip.clone(),
                cores: cores(),
                clock: one(0).zip(one(1)).map(|(base, share)| base * share / 100.0),
                watts: super::package(&all(2)),
                sticks: self.sticks,
                swap: memory.map(|m| [m.ullTotalPageFile.saturating_sub(m.ullAvailPageFile), m.ullTotalPageFile]),
                disk: disk.map(|d| [d.BytesRead as u64, d.BytesWritten as u64]),
                disk_busy: disk.map(|d| [(d.QueryTime - d.IdleTime) as f64, d.QueryTime as f64]),
                disk_heat: heat.filter(|&t| t > 0.0),
                net: network(),
                gpus: gpus.collect(),
                battery: battery(),
                up: Some(unsafe { GetTickCount64() } / 1000),
                ..Extra::default()
            }
        }
    }
}

#[cfg(any(windows, test))]
fn package(meters: &[(String, f64)]) -> Option<f64> {
    let of = |fits: fn(&str) -> bool| meters.iter().filter(|m| fits(&m.0.to_ascii_lowercase())).map(|m| m.1).reduce(|a, b| a + b);
    of(|n| n == "cpu power").or(of(|n| n.starts_with("rapl_package") && n.ends_with("_pkg"))).map(|mw| mw / 1000.0).filter(|&w| w > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn raw(at: Instant, extra: Option<Extra>) -> Raw {
        Raw { at, procs: Vec::new(), busy: None, memory: None, disk: None, gpu: None, extra }
    }

    #[test]
    fn figures_the_system_does_not_give_are_left_out() {
        let at = Instant::now();
        let later = at + Duration::from_secs(2);
        assert_eq!(details(None, &raw(at, Some(Extra::default()))), None, "rates need two reads");
        assert_eq!(details(Some(&raw(at, None)), &raw(later, Some(Extra::default()))), None);
        assert_eq!(details(Some(&raw(at, Some(Extra::default()))), &raw(later, Some(Extra::default()))), Some(Details::default()), "no row and no zero for what is missing");
        let old = Extra { cores: vec![[0.0, 0.0], [5.0, 10.0]], disk: Some([0, 1024]), ..Extra::default() };
        let gpu = Gpu { name: "Arc".into(), key: "luid_1_".into(), heat: Some(51.6), ..Gpu::default() };
        let new = Extra { cores: vec![[1.0, 4.0], [15.0, 20.0]], disk: Some([4096, 1024]), net: Some([9, 9]), clock: Some(3860.0), gpus: vec![gpu], ..Extra::default() };
        let now = Raw { gpu: Some(vec![(1, "LUID_1_phys_0".into(), 0.5), (1, "luid_2_phys_0".into(), 0.9)]), ..raw(later, Some(new)) };
        let d = details(Some(&raw(at, Some(old))), &now).unwrap();
        let row = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(d.cores, [0.25, 1.0]);
        assert_eq!(d.rows, [row("Processor", "3.9 GHz"), row("Arc", "52 °C"), row("Disk", "2 KB/s read · 0 B/s write")], "the network was not known before");
        assert_eq!(d.more, [vec![], vec![], vec![], vec![row("Arc", "50%")]]);
    }

    #[test]
    fn what_each_system_prints_is_read() {
        let mut stick = vec![0u8; 0x5c];
        (stick[0], stick[1], stick[0x0c], stick[0x12]) = (17, 0x5c, 8, 0x23);
        stick[0x20..0x22].copy_from_slice(&7500u16.to_le_bytes());
        let empty = [vec![17u8, 0x22], vec![0; 0x20], vec![0, 0]].concat();
        let table = [vec![1, 4, 0, 0, b'a', 0, 0], empty, stick, vec![0, 0]].concat();
        assert_eq!((sticks(&table), sticks(&table[..50]), sticks(&[])), (Some(("LPDDR5", 7500)), None, None));
        let meters = [("cpu power".to_string(), 21000.0), ("RAPL_Package0_PKG".to_string(), 30000.0)];
        assert_eq!([package(&meters), package(&meters[1..]), package(&[])], [Some(21.0), Some(30.0), None]);
        assert_eq!(disk_line(" 259 0 nvme0n1 10 0 8 1 20 0 16 2 0 3500 9\n 259 1 nvme0n1p1 1 0 2 1 1 0 4 2 0 500 9", 259, 1), Some(([1024, 2048], 0.5)));
        assert_eq!(net_lines("Inter-| x\n face |bytes\n  lo: 5 0 0 0 0 0 0 0 5\neth0: 70 0 0 0 0 0 0 0 30 0", |n| n == "eth0"), Some([70, 30]));
        assert_eq!(net_stat("Name Mtu Network Address Ipkts Ierrs Ibytes Opkts Oerrs Obytes Coll\nlo0 16384 <Link#1> 1 0 9 1 0 9 0\nen0 1500 <Link#4> aa:bb 3 0 700 4 0 300 0\nen0 1500 10.0.0 10.0.0.2 3 - 700 4 - 300 -"), Some([700, 300]));
        assert_eq!(swap_usage("total = 2048.00M  used = 1024.00M  free = 1024.00M  (encrypted)"), Some([1 << 30, 2 << 30]));
        assert_eq!([plain("NVIDIA GeForce RTX 5060 Laptop GPU"), plain("AMD Radeon(TM) 890M Graphics")], ["RTX 5060", "Radeon 890M"]);
    }
}
