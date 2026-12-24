use super::*;
use crate::artifacts::size;
use crate::system::{Monitor, Snapshot, Totals, Use};
use std::sync::Arc;

const VIEWS: [&str; 2] = ["By agent", "By project"];
const GB: u64 = 1 << 30;

#[derive(Default)]
pub struct Card {
    pub pids: Vec<(String, u32)>,
    monitor: Monitor,
    by_project: bool,
    pill: Rubber,
}

fn demo(ids: Vec<String>) -> Snapshot {
    let totals = Totals { cpu: Some(0.34), memory: Some([19 * GB, 32 * GB]), disk: Some([612 * GB, 954 * GB]), gpu: Some(0.12) };
    let row = |(i, id): (usize, String)| {
        let k = i as u64 + 1;
        Use { id, processes: 9 / (i + 1) + 1, cpu: 0.18 / k as f32, memory: 1200 * (GB >> 10) / k, disk: Some((3_400_000 / k) * (i % 3 != 1) as u64), gpu: Some(if i == 0 { 0.06 } else { 0.0 }) }
    };
    Snapshot { ready: true, totals, chats: ids.into_iter().take(6).enumerate().map(row).collect() }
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
            return Arc::new(demo(chats.filter(|a| a.busy()).map(|a| a.id.clone()).collect()));
        }
        let pid = |id: &str| self.system.pids.iter().find(|p| p.0 == id).map(|p| p.1);
        self.system.monitor.watch(chats.map(|a| (a.id.clone(), pid(&a.id))).collect(), &self.roots)
    }

    pub(super) fn system_card(&mut self, ui: &mut Ui, store: &Store, p: &mut Panel, area: Rect, focused: bool) {
        let s = self.system_use(store);
        let (size_, small, row, line) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(18.0));
        let view = Rect { x: area.x, w: area.w, ..ui.well(area) };
        let project = |a: &Agent| match self.config.project_at(&a.home) {
            Some(i) => (self.config.projects[i].name.clone(), self.config.projects[i].folder.clone()),
            None => (crate::config::folder_name(&a.home).unwrap_or_else(|| "No folder".into()), a.home.clone()),
        };
        let by_project = self.system.by_project;
        let rows = merged(s.chats.iter().filter_map(|u| {
            let a = store.get(&u.id)?;
            let (name, folder) = project(a);
            let title = if a.title.is_empty() { name.clone() } else { a.title.lines().next().unwrap_or_default().to_string() };
            Some(if by_project { (name, Use { id: folder.to_string_lossy().into_owned(), ..u.clone() }) } else { (title, u.clone()) })
        }).collect());
        let missing = store.agents.iter().filter(|a| a.parent.is_none() && a.busy() && !s.chats.iter().any(|u| u.id == a.id)).count();
        let note = match (s.ready, missing, rows.is_empty()) {
            (false, ..) => "Measuring…".to_string(),
            (_, 0, true) => "No chat is running on this computer".into(),
            (_, 0, false) => String::new(),
            (_, n, _) => format!("Left out: {}, running elsewhere or with no process Nova can see", inspect::plural(n, "working chat")),
        };
        let (rings_h, each) = (ui.px(104.0), line * 2.0 + ui.px(S12 + 4.0));
        let note_h = if note.is_empty() { 0.0 } else { ui.wrapped_height(&note, small, view.w) + ui.px(S8) };
        let content = rings_h + row + ui.px(S8) + rows.len() as f32 * each + note_h;
        if focused {
            let step = ui.key(NamedKey::ArrowRight) as i32 - ui.key(NamedKey::ArrowLeft) as i32;
            self.system.by_project = if step == 0 { by_project } else { step > 0 };
            p.scroll.target += (ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32) as f32 * ui.px(60.0);
        }
        let mut y = ui.scroll_top(&mut p.scroll, view, content);

        let of = |v: Option<[u64; 2]>| v.map(|[used, all]| (used as f32 / all.max(1) as f32, format!("{} of {}, {} free", size(used), size(all), size(all - used))));
        let plain = |v: Option<f32>| v.map(|v| (v, format!("{:.1}% in use", v * 100.0)));
        let t = &s.totals;
        let rings = [("CPU", "Processor", plain(t.cpu)), ("Memory", "Memory", of(t.memory)), ("Disk", "The disk of your home folder", of(t.disk)), ("GPU", "Graphics, its busiest engine", plain(t.gpu))];
        let cell = view.w / rings.len() as f32;
        for (i, (name, about, value)) in rings.into_iter().enumerate() {
            let at = Rect::new(view.x + cell * i as f32, y, cell, rings_h);
            let seen = at.intersect(&view);
            let (radius, thick) = (ui.px(28.0).min(cell * 0.5 - ui.px(4.0)), ui.px(4.0));
            let centre = Vec2::new((at.x + cell * 0.5).round(), y + ui.px(36.0));
            let share = value.as_ref().map_or(0.0, |v| v.0);
            let shown = ui.count(&format!("system:{name}"), share as f64) as f32;
            if (Rect::new(centre.x - radius, centre.y - radius, radius * 2.0, radius * 2.0)).within(&view) {
                ui.arc(centre, radius, thick, shown, inspect::linear(usage_color(share as f64)), crate::ui::RING_TRACK);
            }
            let head = if value.is_some() { percent(shown) } else { "–".into() };
            for (text, big, tone, top) in [(head.as_str(), size_, TEXT, y + ui.px(27.0)), (name, small, DIM, y + ui.px(72.0))] {
                let w = ui.measure(text, big, Font::Text);
                ui.text_in(text, Rect::new((centre.x - w * 0.5).round(), top, w, line), big, tone, Font::Text, Some(view));
            }
            let said = match &value {
                Some((_, exact)) => format!("{about}\n{exact}"),
                None if s.ready => format!("{about}\nNot available on this computer"),
                None => format!("{about}\nMeasuring…"),
            };
            ui.hint(seen, &said);
            ui.describe(format!("system-ring:{name}"), Role::Label, said.replace('\n', ": "), seen);
        }
        y += rings_h;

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
            let cpu = if s.ready { percent(u.cpu) } else { "–".into() };
            let busy = format!("{cpu} CPU");
            let w = ui.measure(&busy, size_, Font::Text);
            let first = Rect { h: line, ..at };
            ui.text_in(&busy, Rect { x: at.x + at.w - w, w, ..first }, size_, TEXT, Font::Text, Some(view));
            let title = ui.fit(name, size_, Font::Text, at.w - w - ui.px(S12));
            ui.text_in(&title, first, size_, TEXT, Font::Text, Some(view));
            let disk = u.disk.filter(|_| s.ready).map(|d| format!("{}/s", size(d)));
            let gpu = u.gpu.filter(|_| s.ready).map(percent);
            let under = [Some(size(u.memory)), disk.as_ref().map(|d| format!("{d} disk")), gpu.as_ref().map(|g| format!("{g} GPU"))].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            let under = ui.fit(&under, small, Font::Text, at.w);
            ui.text_in(&under, Rect { y: at.y + line, ..first }, small, DIM, Font::Text, Some(view));
            let bar = Rect::new(at.x, at.y + line * 2.0 + ui.px(1.0), at.w, ui.px(3.0));
            ui.fill(bar.intersect(&view), ui.px(1.5), crate::ui::TRACK);
            let filled = Rect { w: bar.w * u.cpu.clamp(0.0, 1.0), ..bar }.intersect(&view);
            if filled.w >= 1.0 && filled.h > 0.0 {
                ui.fill(filled, ui.px(1.5).min(filled.w * 0.5), inspect::linear(usage_color(u.cpu as f64)).map(|c| c as f32 / 255.0));
            }
            let missing = || "not available".to_string();
            let tip = format!("{name}\nCPU\t{cpu} of the whole computer\nMemory\t{}\nReads and writes\t{}\nGPU\t{}\nProcesses\t{}", size(u.memory), disk.unwrap_or_else(missing), gpu.unwrap_or_else(missing), u.processes);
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
        shell.more_run(&mut ui, "system", None);
        assert!(!shell.open, "the same row closes it");
    }
}
