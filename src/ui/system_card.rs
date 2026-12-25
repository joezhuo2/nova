use super::*;
use crate::artifacts::size;
use crate::system::{Details, Monitor, Snapshot, Totals, Use};
use std::sync::Arc;

const VIEWS: [&str; 2] = ["By agent", "By project"];
const GB: u64 = 1 << 30;
const NARROW: f32 = 340.0;

#[derive(Default)]
pub struct Card {
    pub pids: Vec<(String, u32)>,
    monitor: Monitor,
    by_project: bool,
    pill: Rubber,
    last: Arc<Snapshot>,
}

fn demo_details() -> Details {
    let told = |all: &[(&str, &str)]| all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    Details {
        cores: (0..16).map(|i| [0.62, 0.35, 0.18, 0.41, 0.09, 0.27, 0.55, 0.12][i % 8] / (1 + i / 8) as f32).collect(),
        rows: told(&[
            ("Processor", "3.9 GHz · 61 °C · 24 W"),
            ("Radeon 890M", "800 MHz · 52 °C"),
            ("RTX 5060", "1.5 GHz · 48 °C · 1400 rpm"),
            ("Disk", "12.4 MB/s read · 3.1 MB/s write · 41 °C"),
            ("Network", "1.2 MB/s down · 84 KB/s up"),
            ("Battery", "Charging at 38 W"),
        ]),
        more: [
            told(&[("Model", "Ryzen AI 9 HX 370"), ("Processes", "312"), ("Running for", "3d")]),
            told(&[("Type", "LPDDR5"), ("Speed", "7500 MT/s"), ("Committed", "28.0 GB of 48.0 GB")]),
            told(&[("Busy", "4% of the time")]),
            told(&[("Radeon 890M", "12% · 300.0 MB of 512.0 MB · 1.9 GB shared"), ("RTX 5060", "0% · 95.4 MB of 7.9 GB")]),
        ],
    }
}

fn demo(ids: Vec<String>, detailed: bool) -> Snapshot {
    let totals = Totals { cpu: Some(0.34), memory: Some([19 * GB, 32 * GB]), disk: Some([612 * GB, 954 * GB]), gpu: Some(0.12) };
    let row = |(i, id): (usize, String)| {
        let k = i as u64 + 1;
        Use { id, processes: 9 / (i + 1) + 1, cpu: 0.18 / k as f32, memory: 1200 * (GB >> 10) / k, disk: Some((3_400_000 / k) * (i % 3 != 1) as u64), gpu: Some(if i == 0 { 0.06 } else { 0.0 }) }
    };
    Snapshot { ready: true, totals, chats: ids.into_iter().take(6).enumerate().map(row).collect(), details: detailed.then(demo_details) }
}

pub(super) fn rings_height(ui: &Ui) -> f32 {
    ui.px(104.0)
}

pub(super) fn rings(ui: &mut Ui, s: &Snapshot, at: Rect, view: Rect, key: &str, opens: bool) {
    let (size_, small, line) = (ui.px(13.0), ui.px(12.0), ui.px(18.0));
    let of = |v: Option<[u64; 2]>| v.map(|[used, all]| (used as f32 / all.max(1) as f32, format!("{} of {}, {} free", size(used), size(all), size(all - used))));
    let plain = |v: Option<f32>| v.map(|v| (v, format!("{:.1}% in use", v * 100.0)));
    let t = &s.totals;
    let rings = [("CPU", "Processor", plain(t.cpu)), ("Memory", "Memory", of(t.memory)), ("Disk", "The disk of your home folder", of(t.disk)), ("GPU", "Graphics, its busiest engine", plain(t.gpu))];
    let cell = at.w / rings.len() as f32;
    for (i, (name, about, value)) in rings.into_iter().enumerate() {
        let r = Rect { x: at.x + cell * i as f32, w: cell, ..at };
        let seen = r.intersect(&view);
        if seen.h < 1.0 {
            continue;
        }
        if opens && ui.hovered(seen) {
            ui.fill(seen, ui.px(ROUND), HOVER);
        }
        let (radius, thick) = (ui.px(28.0).min(cell * 0.5 - ui.px(4.0)).max(ui.px(8.0)), ui.px(4.0));
        let centre = Vec2::new((r.x + cell * 0.5).round(), r.y + ui.px(36.0));
        let share = value.as_ref().map_or(0.0, |v| v.0);
        let shown = ui.count(&format!("{key}:{name}"), share as f64) as f32;
        if Rect::new(centre.x - radius, centre.y - radius, radius * 2.0, radius * 2.0).overlaps(&view) {
            ui.arc(centre, radius, thick, shown, inspect::linear(usage_color(share as f64)), crate::ui::RING_TRACK, Some(view));
        }
        let head = if value.is_some() { percent(shown) } else { "–".into() };
        for (text, big, tone, top) in [(head.as_str(), size_.min(radius * 0.47), TEXT, r.y + ui.px(27.0)), (name, small, DIM, r.y + ui.px(72.0))] {
            let text = ui.fit(text, big, Font::Text, cell);
            let w = ui.measure(&text, big, Font::Text);
            ui.text_in(&text, Rect::new((centre.x - w * 0.5).round(), top, w, line), big, tone, Font::Text, Some(view));
        }
        let mut said = match &value {
            Some((_, exact)) => format!("{about}\n{exact}"),
            None if s.ready => format!("{about}\nNot available on this computer"),
            None => format!("{about}\nMeasuring…"),
        };
        let mut told = said.replace('\n', ": ");
        for (name, value) in s.details.iter().flat_map(|d| &d.more[i]) {
            said += &format!("\n{name}\t{value}");
            told += &format!(", {name}: {value}");
        }
        ui.hint(seen, &said);
        ui.describe(format!("{key}:{name}"), if opens { Role::Button } else { Role::Label }, told, seen);
    }
}

fn bars(ui: &mut Ui, cores: &[f32], at: Rect, clip: Rect) {
    let gap = ui.px(2.0);
    let each = cores.len().div_ceil(((at.w / ui.px(5.0)) as usize).max(1));
    let sets: Vec<&[f32]> = cores.chunks(each.max(1)).collect();
    let w = (at.w + gap) / sets.len() as f32 - gap;
    for (i, set) in sets.iter().enumerate() {
        let used = set.iter().sum::<f32>() / set.len() as f32;
        let shown = ui.count(&format!("system-core:{i}"), used as f64) as f32;
        let r = Rect { x: at.x + (w + gap) * i as f32, w, ..at };
        ui.fill(r.intersect(&clip), ui.px(1.5), crate::ui::TRACK);
        let h = (r.h * shown.clamp(0.0, 1.0)).max(ui.px(1.0));
        ui.fill(Rect { y: r.y + r.h - h, h, ..r }.intersect(&clip), ui.px(1.5).min(h * 0.5), inspect::linear(usage_color(used as f64)).map(|c| c as f32 / 255.0));
        let first = i * each + 1;
        let name = if set.len() > 1 { format!("Threads {first} to {}", first + set.len() - 1) } else { format!("Thread {first}") };
        ui.hint(Rect { w: w + gap, ..r }.intersect(&clip), &format!("{name}\t{}", percent(used)));
    }
}

fn merged(rows: Vec<(String, Use)>) -> Vec<(String, Use)> {
    let mut all: Vec<(String, Use)> = Vec::new();
    for (name, u) in rows {
        match all.iter_mut().find(|r| r.1.id == u.id) {
            Some((_, sum)) => {
                (sum.processes, sum.cpu, sum.memory) = (sum.processes + u.processes, sum.cpu + u.cpu, sum.memory + u.memory);
                sum.disk = sum.disk.zip(u.disk).map(|(a, b)| a + b).or(sum.disk).or(u.disk);
                sum.gpu = sum.gpu.zip(u.gpu).map(|(a, b)| (a + b).min(1.0)).or(sum.gpu).or(u.gpu);
            }
            None => all.push((name, u)),
        }
    }
    all.sort_by(|a, b| b.1.memory.cmp(&a.1.memory).then_with(|| a.0.cmp(&b.0)));
    all
}

pub(super) fn percent(share: f32) -> String {
    match share * 100.0 {
        p if p > 0.0 && p < 1.0 => "<1%".into(),
        p => format!("{p:.0}%"),
    }
}

impl Shell {
    pub fn toggle_system(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.system && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.focus_on(ui, "", Panel { system: true, ..Panel::default() });
        }
    }

    pub fn system_use(&self, store: &Store) -> Arc<Snapshot> {
        let chats = store.agents.iter().filter(|a| a.parent.is_none() && crate::remote::split(&a.folder).is_none());
        if self.repos.demo.is_some() {
            return Arc::new(demo(chats.filter(|a| a.busy()).map(|a| a.id.clone()).collect(), self.config.system_details));
        }
        let pid = |id: &str| self.system.pids.iter().find(|p| p.0 == id).map(|p| p.1);
        self.system.monitor.watch(chats.map(|a| (a.id.clone(), pid(&a.id))).collect(), &self.roots, self.config.system_details)
    }

    pub(super) fn system_card(&mut self, ui: &mut Ui, store: &Store, p: &mut Panel, area: Rect, focused: bool) {
        let s = self.system_use(store);
        let (size_, small, row, line) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(18.0));
        let view = Rect { x: area.x, w: area.w, ..ui.well(area) };
        let project = |a: &Agent| match self.config.project_at(&a.home) {
            Some(i) => (crate::privacy::project(&self.config.projects[i].name).into_owned(), self.config.projects[i].folder.clone()),
            None => (crate::config::folder_shown(&a.home).unwrap_or_else(|| "No folder".into()), a.home.clone()),
        };
        let by_project = self.system.by_project;
        let rows = merged(s.chats.iter().filter_map(|u| {
            let a = store.get(&u.id)?;
            let (name, folder) = project(a);
            let title = if a.title.is_empty() { name.clone() } else { crate::privacy::chat(&a.id, a.title.lines().next().unwrap_or_default()).into_owned() };
            Some(if by_project { (name, Use { id: folder.to_string_lossy().into_owned(), ..u.clone() }) } else { (title, u.clone()) })
        }).collect());
        let missing = store.agents.iter().filter(|a| a.parent.is_none() && a.busy() && !s.chats.iter().any(|u| u.id == a.id)).count();
        let note = match (s.ready, missing, rows.is_empty()) {
            (false, ..) => "Measuring…".to_string(),
            (_, 0, true) => "No chat is running on this computer".into(),
            (_, 0, false) => String::new(),
            (_, n, _) => format!("Left out: {}, running elsewhere or with no process Nova can see", ui.tally("system:left-out", n, "working chat")),
        };
        let (rings_h, each) = (rings_height(ui), line * 2.0 + ui.px(S12 + 4.0));
        if s.details.is_some() {
            self.system.last = s.clone();
        }
        let on = self.config.system_details;
        let open = ui.collapse("fold:system-details", on && s.details.is_some());
        let last = self.system.last.clone();
        let told = last.details.as_ref().filter(|_| open > 0.0);
        let stacked = view.w < ui.px(NARROW);
        let fact = if stacked { line * 2.0 + ui.px(S8) } else { ui.px(S24) };
        let facts_h = told.map_or(0.0, |d| ((!d.cores.is_empty()) as usize + d.rows.len()) as f32 * fact + ui.px(S8));
        let note_h = if note.is_empty() { 0.0 } else { ui.wrapped_height(&note, small, view.w) + ui.px(S8) };
        let content = rings_h + row + facts_h * open + ui.px(S8) + row + ui.px(S8) + rows.len() as f32 * each + note_h;
        if focused {
            let step = ui.key(NamedKey::ArrowRight) as i32 - ui.key(NamedKey::ArrowLeft) as i32;
            self.system.by_project = if step == 0 { by_project } else { step > 0 };
            p.scroll.target += (ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32) as f32 * ui.px(60.0);
        }
        let mut y = ui.scroll_top(&mut p.scroll, view, content);
        rings(ui, &s, Rect::new(view.x, y, view.w, rings_h), view, "system-ring", false);
        y += rings_h;

        let r = Rect::new(view.x, y, view.w, row);
        let hit = r.intersect(&view);
        if hit.h >= 1.0 {
            if ui.hovered(hit) {
                ui.fill(ui.bleed(r).intersect(&ui.bleed(view)), ui.px(ROUND), HOVER);
            }
            let track = switch_track(ui, r.x + r.w, r);
            if track.within(&view) {
                ui.switch("switch:system-details", track, on, super::super::KEY);
            }
            let mut room = Rect { w: track.x - r.x - ui.px(S12), ..r };
            let name = ui.fit("Detailed", size_, Font::Text, room.w);
            let w = ui.text_in(&name, room, size_, TEXT, Font::Text, Some(view)) + ui.px(S12);
            if on && s.details.is_none() {
                (room.x, room.w) = (room.x + w, (room.w - w).max(0.0));
                let wait = ui.fit("Measuring…", small, Font::Text, room.w);
                ui.text_in(&wait, room, small, DIM, Font::Text, Some(view));
            }
            ui.hint(hit, "Temperatures, clock speeds, throughput and power, as far as this computer gives them");
            let node = ui.access.len();
            ui.describe("system-details", Role::CheckBox, "Detailed: temperatures, clock speeds, throughput and power", hit);
            ui.access[node].value = Some(if on { "on" } else { "off" }.into());
            if ui.clicked(hit) {
                self.config.system_details = !on;
                self.config.save();
            }
        }
        y += row;
        if let Some(d) = told {
            let clip = Rect::new(view.x, y, view.w, facts_h * open).intersect(&view);
            let threads = (!d.cores.is_empty()).then(|| (inspect::plural(d.cores.len(), "thread"), String::new()));
            for (i, (name, value)) in threads.iter().chain(&d.rows).enumerate() {
                let r = Rect::new(view.x, y + fact * i as f32, view.w, fact);
                let seen = r.intersect(&clip);
                if seen.h < 1.0 {
                    continue;
                }
                let head = Rect { h: if stacked { line } else { fact }, ..r };
                let label = ui.fit(name, small, Font::Text, if stacked { r.w } else { r.w * 0.34 });
                ui.text_in(&label, head, small, DIM, Font::Text, Some(clip));
                let left = if stacked { 0.0 } else { r.w * 0.34 + ui.px(S12) };
                let body = Rect { x: r.x + left, y: if stacked { r.y + line } else { r.y }, w: r.w - left, h: head.h };
                let spoken = if value.is_empty() {
                    let h = ui.px(S12);
                    bars(ui, &d.cores, Rect { y: (body.y + (body.h - h) * 0.5).round(), h, ..body }, clip);
                    format!("{name}, the busiest at {}", percent(d.cores.iter().copied().fold(0.0, f32::max)))
                } else {
                    let value = &ui.counted_text(&format!("system-fact:{name}"), value);
                    let shown = ui.fit(value, small, Font::Text, body.w);
                    let w = ui.measure(&shown, small, Font::Text);
                    ui.text_in(&shown, if stacked { body } else { Rect { x: body.x + body.w - w, w, ..body } }, small, TEXT, Font::Text, Some(clip));
                    if label != *name || shown != *value {
                        ui.hint(seen, &format!("{name}\n{value}"));
                    }
                    format!("{name}: {value}")
                };
                ui.describe(format!("system-fact:{i}"), Role::Label, spoken, seen);
            }
        }
        y += facts_h * open + ui.px(S8);

        let nav = Rect::new(view.x, y, view.w, row);
        y += row + ui.px(S8);
        let pos = self.system.pill.toward(by_project as u8 as f32, ui.motion_dt());
        let tips = ["Each chat with everything it started", "The chats of one project folder added up"].map(String::from);
        if let Some(i) = pills_in(ui, &VIEWS, by_project as usize, pos, nav, nav.intersect(&view), "system-view", &tips) {
            self.system.by_project = i == 1;
        }
        for (name, u) in &rows {
            let at = Rect::new(view.x, y, view.w, each - ui.px(S12));
            y += each;
            let seen = at.intersect(&view);
            if seen.h < 1.0 {
                continue;
            }
            let cpu_end = if s.ready { percent(u.cpu) } else { "–".into() };
            let roll = |ui: &mut Ui, what: &str, n: f64| ui.count(&format!("system:{by_project}:{}:{what}", u.id), n);
            let cpu = if s.ready { percent(roll(ui, "cpu", u.cpu as f64) as f32) } else { "–".into() };
            let busy = format!("{cpu} CPU");
            let w = ui.measure(&busy, size_, Font::Text);
            let first = Rect { h: line, ..at };
            ui.text_in(&busy, Rect { x: at.x + at.w - w, w, ..first }, size_, TEXT, Font::Text, Some(view));
            let title = ui.fit(name, size_, Font::Text, at.w - w - ui.px(S12));
            ui.text_in(&title, first, size_, TEXT, Font::Text, Some(view));
            let disk = u.disk.filter(|_| s.ready).map(|d| format!("{}/s", size(d)));
            let gpu = u.gpu.filter(|_| s.ready).map(percent);
            let memory = size(roll(ui, "memory", u.memory as f64) as u64);
            let disk_now = u.disk.filter(|_| s.ready).map(|d| format!("{}/s disk", size(roll(ui, "disk", d as f64) as u64)));
            let gpu_now = u.gpu.filter(|_| s.ready).map(|g| format!("{} GPU", percent(roll(ui, "gpu", g as f64) as f32)));
            let under = [Some(memory), disk_now, gpu_now].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            let under = ui.fit(&under, small, Font::Text, at.w);
            ui.text_in(&under, Rect { y: at.y + line, ..first }, small, DIM, Font::Text, Some(view));
            let bar = Rect::new(at.x, at.y + line * 2.0 + ui.px(1.0), at.w, ui.px(3.0));
            ui.fill(bar.intersect(&view), ui.px(1.5), crate::ui::TRACK);
            let filled = Rect { w: bar.w * (roll(ui, "cpu", u.cpu as f64) as f32).clamp(0.0, 1.0), ..bar }.intersect(&view);
            if filled.w >= 1.0 && filled.h > 0.0 {
                ui.fill(filled, ui.px(1.5).min(filled.w * 0.5), inspect::linear(usage_color(u.cpu as f64)).map(|c| c as f32 / 255.0));
            }
            let missing = || "not available".to_string();
            let tip = format!("{name}\nCPU\t{cpu_end} of the whole computer\nMemory\t{}\nReads and writes\t{}\nGPU\t{}\nProcesses\t{}", size(u.memory), disk.unwrap_or_else(missing), gpu.unwrap_or_else(missing), u.processes);
            ui.hint(seen, &tip);
            ui.describe(format!("system-row:{}", u.id), Role::Label, spoken(&tip), seen);
        }
        if !note.is_empty() {
            ui.wrapped(&note, Vec2::new(view.x, y), small, DIM, Font::Text, view.w, Some(view));
            ui.describe("system-note", Role::Label, note.clone(), Rect::new(view.x, y, view.w, note_h).intersect(&view));
        }
        ui.scroll_cue(p.scroll.pos, content, ui.bleed(view));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chats_of_one_project_are_added_up_and_the_largest_comes_first() {
        let u = |id: &str, memory: u64, disk: Option<u64>| Use { id: id.into(), processes: 2, cpu: 0.25, memory, disk, gpu: None };
        let rows = merged(vec![("api".into(), u("/work/api", 10, Some(5))), ("web".into(), u("/work/web", 15, None)), ("api".into(), u("/work/api", 10, Some(7)))]);
        assert_eq!(rows, [("api".to_string(), Use { processes: 4, cpu: 0.5, ..u("/work/api", 20, Some(12)) }), ("web".to_string(), u("/work/web", 15, None))]);
        assert_eq!([percent(0.004), percent(0.0), percent(0.345)], ["<1%", "0%", "34%"]);
    }

    #[test]
    fn the_system_card_shows_the_rings_and_turns_from_agents_to_projects() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.repos.demo = Some(crate::agents::demo::repo());
        let store = crate::agents::demo::store();
        let frame = |ui: &mut Ui, shell: &mut Shell, at: Option<Vec2>| {
            ui.begin(Vec2::new(1280.0, 900.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (at, at.is_some(), at.is_some());
            shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        };
        shell.more_run(&mut ui, "system", None);
        (0..60).for_each(|_| frame(&mut ui, &mut shell, None));
        assert!(shell.top().system && !shell.top().side() && shell.shows("system") && shell.shows("manage"));
        let said = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone()).unwrap_or_default();
        assert_eq!(said(&ui, "system-ring:Memory"), "Memory: 19.0 GB of 32.0 GB, 13.0 GB free");
        let count = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("system-row:")).count();
        let (agents, id) = (count(&ui), store.agents.iter().find(|a| a.parent.is_none() && a.busy()).unwrap().id.clone());
        assert!(agents > 0 && said(&ui, &format!("system-row:{id}")).contains("CPU 18% of the whole computer"), "{}", said(&ui, &format!("system-row:{id}")));
        let tab = ui.access.iter().find(|a| a.key == "system-view:By project").unwrap().rect;
        frame(&mut ui, &mut shell, Some(Vec2::new(tab.x + 5.0, tab.y + 5.0)));
        (0..60).for_each(|_| frame(&mut ui, &mut shell, None));
        assert!(shell.system.by_project && count(&ui) > 0 && said(&ui, &format!("system-row:{id}")).is_empty());
        assert!(said(&ui, "system-fact:0").is_empty(), "the extra figures are off at first");
        let switch = ui.access.iter().find(|a| a.key == "system-details").unwrap().rect;
        frame(&mut ui, &mut shell, Some(Vec2::new(switch.x + 5.0, switch.y + 5.0)));
        (0..60).for_each(|_| frame(&mut ui, &mut shell, None));
        assert!(shell.config.system_details && said(&ui, "system-fact:0").starts_with("16 threads") && said(&ui, "system-ring:Memory").contains("Speed: 7500 MT/s"));
        shell.more_run(&mut ui, "system", None);
        assert!(!shell.open, "the same row closes it");
    }
}
