use super::inspect::{count, duration, plural};
use super::{Font, Rect, Scroll, Ui, DIM, RED, TEXT, ROUND, ROW, S12, S16, S4, S8};
use crate::usage::{self, Models, Range, Summary, Tokens, RANGES};
use accesskit::Role;
use glam::Vec2;
use std::path::PathBuf;
use winit::keyboard::NamedKey;

const EXPLAIN: &str = "Tokens are input, output and cache writes. Cache reads, the context sent again on every turn, are counted apart so they do not drown the rest.";

#[derive(Default)]
pub struct Card {
    pub hub: usage::Hub,
    range: Range,
    shown: Option<(Range, u64, i64, Summary)>,
    row: bool,
    pill: super::anim::Rubber,
    by_sessions: bool,
    ascending: bool,
    switches: u64,
    by_project: bool,
    view_pill: super::anim::Rubber,
    turns: u64,
    today: Option<(u64, i64, u64)>,
}

const TOP: usize = 5;

struct Part {
    name: String,
    value: u64,
    tip: String,
    bands: Vec<(u32, f32)>,
}

fn colours(by: &Models) -> Vec<(u32, f32)> {
    let mut all: Vec<(u32, f32)> = Vec::new();
    for (m, share) in usage::bands(by) {
        let rgb = crate::scene::live::model_rgb(m);
        match all.iter_mut().find(|b| b.0 == rgb) {
            Some(b) => b.1 += share,
            None => all.push((rgb, share)),
        }
    }
    if all.is_empty() { vec![(super::UNKNOWN_MODEL, 1.0)] } else { all }
}

fn blend(parts: &[(u64, &[(u32, f32)])]) -> Vec<(u32, f32)> {
    let total = parts.iter().map(|p| p.0).sum::<u64>().max(1) as f32;
    let mut all: Vec<(u32, f32)> = Vec::new();
    for (value, bands) in parts {
        for (rgb, share) in *bands {
            let part = share * *value as f32 / total;
            match all.iter_mut().find(|b| b.0 == *rgb) {
                Some(b) => b.1 += part,
                None => all.push((*rgb, part)),
            }
        }
    }
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all
}

fn slices(mut all: Vec<Part>, total: u64, unit: &str, temporary: &[(u32, f32)]) -> Vec<Part> {
    all.retain(|p| p.value > 0);
    all.sort_by(|a, b| b.value.cmp(&a.value));
    let rest = all.split_off(all.len().min(TOP));
    let other = total.saturating_sub(all.iter().map(|p| p.value).sum());
    if other > 0 {
        let named: u64 = rest.iter().map(|p| p.value).sum();
        let mut tip = format!("Other\t{} {unit}", exact(other));
        for p in rest.iter().take(8) {
            tip += &format!("\n{}\t{}", p.name, exact(p.value));
        }
        if rest.len() > 8 {
            tip += &format!("\n{} more\t{}", rest.len() - 8, exact(rest[8..].iter().map(|p| p.value).sum()));
        }
        if other > named {
            tip += &format!("\nTemporary folders\t{}", exact(other - named));
        }
        let mut mixed: Vec<(u64, &[(u32, f32)])> = rest.iter().map(|p| (p.value, p.bands.as_slice())).collect();
        mixed.push((other.saturating_sub(named), temporary));
        let bands = blend(&mixed);
        all.push(Part { name: "Other".into(), value: other, tip, bands });
    }
    all
}

fn slice_at(off: Vec2, inner: f32, outer: f32, shares: &[f32]) -> Option<usize> {
    if !(inner..=outer).contains(&off.length()) {
        return None;
    }
    let turn = off.x.atan2(-off.y).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
    let mut to = 0.0;
    shares.iter().position(|s| {
        to += s;
        turn < to
    })
}

fn share_bar(ui: &mut Ui, bar: Rect, by: &Models) {
    let mut x = bar.x;
    for (rgb, part) in colours(by) {
        let w = bar.w * part;
        ui.fill(Rect { x, w, ..bar }, ui.px(1.5).min(w * 0.5), crate::scene::srgb(rgb).extend(0.9).to_array());
        x += w;
    }
}

fn provider_tip(p: &usage::Provider, share: f32) -> String {
    let ([sent, pass, fail], [took, left]) = (p.fixes, p.hunks);
    let tokens = if p.reported { exact(p.tokens.counted()) } else { "not reported".into() };
    let quiet = if p.reported { String::new() } else { format!("\n{} does not write token counts to disk", p.name()) };
    format!("{}\nSessions\t{} ({:.0}%)\nMessages\t{}\nTokens\t{tokens}\nAuto-fix CI\t{sent} sent, {pass} passed, {fail} failed\nDiff hunks\t{took} accepted, {left} rejected{quiet}", p.name(), exact(p.sessions as u64), share * 100.0, exact(p.messages as u64))
}

fn project_tip(p: &usage::Project, share: f32) -> String {
    let place = if p.path.is_empty() { crate::privacy::folder(&p.name).into_owned() } else { crate::privacy::place(std::path::Path::new(&p.path)) };
    format!("{place}\nSessions\t{}\nTokens\t{} ({:.0}%)\n{}", exact(p.sessions as u64), exact(p.tokens.counted()), share * 100.0, split(&p.tokens))
}

pub enum Event {
    Insights,
    Open(PathBuf),
}

pub fn exact(n: u64) -> String {
    let digits = n.to_string();
    digits.chars().enumerate().flat_map(|(i, c)| [(i > 0 && (digits.len() - i) % 3 == 0).then_some(','), Some(c)]).flatten().collect()
}

fn tint(model: &str, alpha: f32) -> [f32; 4] {
    crate::scene::srgb(crate::scene::live::model_rgb(model)).extend(alpha).to_array()
}

fn name(model: &str) -> String {
    match super::bar::model_label(model) {
        n if n != model => n,
        _ => match model.split_once(':') {
            Some((provider, bare)) => format!("{} ({})", if bare.is_empty() { "Unknown model" } else { bare }, crate::agents::acp::provider(model).map_or(provider, |p| p.0.name)),
            None => model.trim_start_matches("claude-").to_string(),
        },
    }
}

fn split(t: &Tokens) -> String {
    format!("Input\t{}\nOutput\t{}\nCache writes\t{}\nCache reads\t{}", exact(t.input), exact(t.output), exact(t.write), exact(t.read))
}

impl Card {
    pub fn names(&self, each: &mut dyn FnMut(crate::privacy::Name)) {
        for p in self.shown.iter().flat_map(|s| &s.3.projects) {
            each(crate::privacy::Name::Dir(std::path::Path::new(&p.path)));
            each(crate::privacy::Name::Text(crate::privacy::Kind::Folder, "", &p.name));
        }
    }

    pub fn today(&mut self) -> Option<u64> {
        let (files, version) = {
            let h = usage::lock(&self.hub);
            (h.files.clone(), h.version)
        };
        if files.is_empty() {
            return None;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let offset = crate::platform::utc_offset();
        let day = (now as i64 + offset).div_euclid(86_400);
        if self.today.is_none_or(|t| (t.0, t.1) != (version, day)) {
            let tokens = usage::summary(&files, &[], Range::Week, now, offset).buckets.last().map_or(0, |b| b.total().counted());
            self.today = Some((version, day, tokens));
        }
        self.today.map(|t| t.2)
    }

    pub fn draw(&mut self, ui: &mut Ui, scroll: &mut Scroll, area: Rect, focused: bool) -> Option<Event> {
        let (size, small, row, line, prow, ch) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(22.0), ui.px(28.0), ui.px(120.0));
        let view = Rect { x: area.x, w: area.w, ..ui.well(area) };
        let (files, said, version, scanning, running, report) = {
            let h = usage::lock(&self.hub);
            (h.files.clone(), h.outcomes.clone(), h.version, h.scanning, h.insights.map(|t| t.elapsed().as_millis() as u64), h.report.clone())
        };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let offset = crate::platform::utc_offset();
        let day = (now as i64 + offset).div_euclid(86_400);
        if focused {
            let step = i32::from(ui.key(NamedKey::ArrowRight)) - i32::from(ui.key(NamedKey::ArrowLeft));
            let at = RANGES.iter().position(|r| r.0 == self.range).unwrap_or(0) as i32;
            let next = RANGES[(at + step).clamp(0, RANGES.len() as i32 - 1) as usize].0;
            self.switches += u64::from(next != self.range);
            self.range = next;
            self.row = (self.row || ui.key(NamedKey::ArrowDown)) && !ui.key(NamedKey::ArrowUp);
        }
        let range = self.range;
        let at = RANGES.iter().position(|r| r.0 == range).unwrap_or(0);
        if self.shown.is_none() {
            self.pill = super::anim::Rubber::new(at as f32);
        }
        let s = match self.shown.take() {
            Some(s) if (s.0, s.1, s.2) == (range, version, day) => s.3,
            _ => usage::summary(&files, &said, range, now, offset),
        };
        let (mut event, mut pick) = (None, None);
        let waiting = files.is_empty();
        let explain_h = ui.wrapped_height(EXPLAIN, small, view.w) + ui.px(S8);
        let dot = ui.px(8.0);
        let mut legend = Vec::new();
        let (mut lx, mut ly) = (0.0, 0.0);
        for m in &s.models {
            let label = name(m);
            let w = dot + ui.px(S4) + ui.measure(&label, small, Font::Text);
            if lx > 0.0 && lx + w > view.w {
                (lx, ly) = (0.0, ly + line);
            }
            legend.push((m.as_str(), label, lx, ly));
            lx += w + ui.px(S16);
        }
        let legend_h = ly + line;
        let (sub, block) = (ui.px(18.0), prow + ui.px(12.0));
        let by_provider = line + s.providers.len() as f32 * block + ui.px(S12);
        let table = if self.by_project { line + s.projects.len() as f32 * prow } else { by_provider };
        let donut_h = ui.px(132.0);
        let body = if waiting { line } else { line + ch + ui.px(S16) + legend_h + explain_h + ui.px(4.0) + row + donut_h + table };
        let content = if report.is_some() { row } else { 0.0 } + body;
        // the range tabs and the report button stay put above the list
        let top = Rect::new(view.x, view.y, view.w, row);
        let view = Rect { y: view.y + row, h: (view.h - row).max(0.0), ..view };
        let mut y = ui.scroll_top(scroll, view, content);

        let names = RANGES.map(|r| r.1);
        let tips = names.map(|n| format!("Show {}", n.to_lowercase()));
        let pos = self.pill.toward(at as f32, ui.motion_dt());
        if let Some(i) = super::bar::pills(ui, &names, at, pos, Rect { y: top.y + ui.px(3.0), h: row - ui.px(3.0), ..top }, "usage-range", &tips) {
            pick = Some(RANGES[i].0);
        }
        let word = match running {
            Some(ms) => format!("Creating the report… {}", duration(ms)),
            None => "Create insights report".to_string(),
        };
        let tight = view.w < ui.px(430.0);
        let shown = match running {
            _ if !tight => word.as_str(),
            Some(_) => "Creating…",
            None => "Insights",
        };
        if focused && self.row && running.is_none() {
            let w = ui.measure(shown, small, Font::Text) + ui.px(S16);
            ui.fill(Rect::new(view.x + view.w - w, top.y + ui.px(S4), w, row - ui.px(S8)), ui.px(ROUND), super::KEY_HOVER);
        }
        let c = super::bar::word_chip(ui, shown, view.x + view.w, top, top);
        if running.is_some() && !tight {
            ui.row_orb(Rect { x: c.x - ui.px(24.0), ..c }, Some(top));
        }
        if running.is_none() {
            ui.hint(c, "Runs Claude Code's own /insights in the background. It reads your sessions, uses tokens from your plan and can take a few minutes. The report opens in your browser");
            if ui.clicked(c) || (focused && self.row && ui.key(NamedKey::Enter)) {
                event = Some(Event::Insights);
            }
        }
        ui.describe("usage-insights", Role::Button, word.clone(), c);

        if let Some(r) = &report {
            let at = Rect::new(view.x, y, view.w, row);
            y += row;
            let label = at;
            let (text, tone, chip) = match r {
                Ok(_) => ("The insights report opened in your browser".to_string(), DIM, Some("Open again")),
                Err(e) => (format!("The insights report failed: {e}"), RED, None),
            };
            let mut room = label.w;
            if let (Some(word), Ok(path)) = (chip, r) {
                let c = super::bar::word_chip(ui, word, label.x + label.w, at, view).intersect(&view);
                room = c.x - label.x - ui.px(8.0);
                ui.hint(c, &crate::privacy::place(path));
                ui.describe("usage-report-open", Role::Button, "Open the insights report again", c);
                if ui.clicked(c) {
                    event = Some(Event::Open(path.clone()));
                }
            }
            let fitted = ui.fit(&text, size, Font::Text, room);
            ui.text_in(&fitted, label, size, tone, Font::Text, Some(view));
            ui.describe("usage-report", if tone == RED { Role::Alert } else { Role::Label }, text.clone(), at.intersect(&view));
            if fitted != text {
                ui.hint(at.intersect(&view), &text);
            }
        }

        let roll = |ui: &mut Ui, key: &str, n: u64| ui.count(&format!("usage:{range:?}:{key}"), n as f64).round() as u64;
        let said = |[sessions, messages, tokens, read, done]: [u64; 5]| match scanning {
            Some((_, total)) if waiting && total > 0 => format!("Reading transcripts: {} of {} files…", exact(done), exact(total as u64)),
            Some(_) if waiting => "Looking for transcripts…".to_string(),
            _ if waiting => "No token use found in any provider's transcripts yet".to_string(),
            _ => format!("{} · {} · {} tokens · {} cache reads{}", plural(sessions as usize, "session"), plural(messages as usize, "message"), count(tokens), count(read), if scanning.is_some() { " · updating…" } else { "" }),
        };
        let goal = [s.sessions as u64, s.messages as u64, s.tokens.counted(), s.tokens.read, scanning.map_or(0, |d| d.0 as u64)];
        let now_at = [roll(ui, "sessions", goal[0]), roll(ui, "messages", goal[1]), roll(ui, "tokens", goal[2]), roll(ui, "read", goal[3]), roll(ui, "done", goal[4])];
        let (totals, spoken) = (said(now_at), said(goal));
        let at = Rect::new(view.x, y, view.w, line);
        y += line;
        let lead = if scanning.is_some() { ui.row_orb(at, Some(view)) } else { 0.0 };
        let fitted = ui.fit(&totals, size, Font::Text, at.w - lead);
        ui.text_in(&fitted, Rect { x: at.x + lead, ..at }, size, if waiting { DIM } else { TEXT }, Font::Text, Some(view));
        ui.describe("usage-totals", Role::Label, spoken.clone(), at.intersect(&view));
        if fitted != totals {
            ui.hint(at.intersect(&view), &spoken);
        }
        if waiting {
            ui.scroll_cue(scroll.pos, scroll.content, ui.bleed(view));
            scroll.content += row;
            self.switches += u64::from(pick.is_some_and(|p| p != range));
            (self.range, self.shown) = (pick.unwrap_or(range), Some((range, version, day, s)));
            return event;
        }

        let chart = Rect::new(view.x, y, view.w, ch);
        y += ch;
        let max = s.buckets.iter().map(|b| b.total().counted()).max().unwrap_or(0).max(1) as f32;
        let n = s.buckets.len().max(1) as f32;
        let gap = if n > 40.0 { ui.px(1.0) } else { ui.px(2.0) };
        let grown = (1.0 - (self.switches as f64 - ui.count("usage:grow", self.switches as f64))).clamp(0.0, 1.0) as f32;
        let bw = ((chart.w - gap * (n - 1.0)) / n).max(1.0);
        ui.fill(Rect::new(chart.x, chart.y + chart.h - ui.px(1.0), chart.w, ui.px(1.0)).intersect(&view), 0.0, super::HAIR);
        for (i, b) in s.buckets.iter().enumerate() {
            let col = Rect::new(chart.x + i as f32 * (bw + gap), chart.y, bw, chart.h);
            let shown = col.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            if ui.hovered(shown) {
                ui.fill(shown, ui.px(3.0), super::TRACK);
            }
            let rise = ((grown - 0.3 * i as f32 / n) / 0.7).clamp(0.0, 1.0);
            let mut base = chart.y + chart.h;
            let parts: Vec<(&String, u64)> = s.models.iter().filter_map(|m| Some((m, b.by.get(m)?.counted()))).filter(|p| p.1 > 0).collect();
            for &(m, t) in &parts {
                let h = (t as f32 / max * chart.h).max(ui.px(1.0)) * rise;
                let seg = Rect::new(col.x, base - h, bw, h).intersect(&view);
                base -= h;
                if seg.h > 0.0 {
                    ui.fill(seg, ui.px(1.5).min(bw * 0.5), tint(m, 0.9));
                }
            }
            let total = b.total();
            let parts: String = parts.iter().map(|(m, t)| format!("\n{}\t{}", name(m), exact(*t))).collect();
            ui.hint(shown, &format!("{}\t{} tokens{parts}\nCache reads\t{}", b.label, exact(total.counted()), exact(total.read)));
        }
        let what = match (self.range, s.step) {
            (Range::Today, _) => "Tokens per hour, today",
            (Range::Week, _) => "Tokens per day, last 7 days",
            (Range::Month, _) => "Tokens per day, last 30 days",
            (_, "week") => "Tokens per week, all time",
            _ => "Tokens per month, all time",
        };
        let listed: Vec<String> = s.buckets.iter().filter(|b| b.total().counted() > 0).map(|b| format!("{} {}", b.label, count(b.total().counted()))).collect();
        ui.describe("usage-chart", Role::Image, format!("{what}: {}", if listed.is_empty() { "none".to_string() } else { listed.join(", ") }), chart.intersect(&view));

        let axis = Rect::new(view.x, y, view.w, ui.px(18.0));
        y += axis.h;
        let last = s.buckets.len().saturating_sub(1);
        let mut drawn = Vec::new();
        for (k, i) in [0, last / 2, last].into_iter().enumerate() {
            let Some(b) = s.buckets.get(i).filter(|_| !drawn.contains(&i)) else { continue };
            drawn.push(i);
            let w = ui.measure(&b.label, small, Font::Text);
            let x = match k {
                0 => chart.x,
                1 => chart.x + i as f32 * (bw + gap) + (bw - w) * 0.5,
                _ => chart.x + chart.w - w,
            };
            ui.text_in(&b.label, Rect { x, w, ..axis }, small, DIM, Font::Text, Some(view));
        }

        let area = Rect::new(view.x, y, view.w, legend_h);
        y += legend_h;
        for (m, label, lx, ly) in &legend {
            let at = Rect::new(view.x + lx, area.y + ly, view.w - lx, line);
            let d = Rect::new(at.x, at.y + ((line - dot) * 0.5).round(), dot, dot);
            if d.within(&view) {
                ui.fill(d, dot, tint(m, 1.0));
            }
            ui.text_in(label, Rect { x: at.x + dot + ui.px(S4), ..at }, small, DIM, Font::Text, Some(view));
        }
        ui.describe("usage-legend", Role::Label, format!("Colours by model: {}", legend.iter().map(|l| l.1.as_str()).collect::<Vec<_>>().join(", ")), area.intersect(&view));
        ui.wrapped(EXPLAIN, Vec2::new(view.x, y), small, DIM, Font::Text, view.w, Some(view));
        ui.describe("usage-explain", Role::Label, EXPLAIN, Rect::new(view.x, y, view.w, explain_h).intersect(&view));
        y += explain_h + ui.px(4.0);

        let nav = Rect::new(view.x, y + ui.px(3.0), view.w, row - ui.px(3.0));
        y += row;
        let views = ["By provider", "By project"];
        let tips = ["Each provider's share of sessions, messages and tokens", "Tokens and sessions for each project folder"].map(String::from);
        let pos = self.view_pill.toward(self.by_project as u8 as f32, ui.motion_dt());
        if let Some(i) = super::bar::pills_in(ui, &views, self.by_project as usize, pos, nav, nav.intersect(&view), "usage-view", &tips) {
            self.turns += u64::from(self.by_project != (i == 1));
            self.by_project = i == 1;
        }
        let by_project = self.by_project;

        let unit = if by_project { "tokens" } else { "sessions" };
        let total = if by_project { s.tokens.counted() } else { s.providers.iter().map(|p| p.sessions as u64).sum() };
        let of = |n: u64| n as f32 / total.max(1) as f32;
        let parts = match by_project {
            true => s.projects.iter().map(|p| Part { name: crate::privacy::folder(&p.name).into_owned(), value: p.tokens.counted(), tip: project_tip(p, of(p.tokens.counted())), bands: colours(&p.by) }).collect(),
            false => s.providers.iter().map(|p| Part { name: p.name().to_string(), value: p.sessions as u64, tip: provider_tip(p, of(p.sessions as u64)), bands: colours(&p.by) }).collect(),
        };
        let parts = slices(parts, total, unit, &colours(&s.temporary));
        let shares: Vec<f32> = parts.iter().map(|p| of(p.value)).collect();
        let band = Rect::new(view.x, y, view.w, donut_h);
        y += donut_h;
        let (outer, thick) = (ui.px(52.0), ui.px(15.0));
        let centre = Vec2::new((band.x + band.w * 0.5).round(), (band.y + band.h * 0.5).round());
        let reach = Rect::new(centre.x - outer, centre.y - outer, outer * 2.0, outer * 2.0).intersect(&view);
        let over = ui.input.cursor.filter(|_| ui.hovered(reach)).and_then(|c| slice_at(c - centre, outer - thick - ui.px(4.0), outer + ui.px(4.0), &shares));
        let swept = (1.0 - (self.turns as f64 - ui.count("usage:sweep", self.turns as f64))).clamp(0.0, 1.0) as f32;
        let gap = if shares.len() > 1 { ui.px(1.0) / (std::f32::consts::TAU * (outer - thick * 0.5)) } else { 0.0 };
        if parts.is_empty() {
            ui.slice(centre, outer, thick, [0.0, 1.0], super::TRACK, Some(view));
        }
        let mut from = 0.0;
        for (i, (p, share)) in parts.iter().zip(&shares).enumerate() {
            let to = from + share;
            let lift = ui.transition(&format!("usage-slice:{i}"), over == Some(i), super::anim::FAST) * ui.px(3.0);
            let quiet = ui.transition(&format!("usage-quiet:{i}"), over.is_some_and(|o| o != i), super::anim::FAST);
            let (mut a, end) = ((from + gap) * swept, (to - gap) * swept);
            let room = end - a;
            for (rgb, part) in p.bands.iter().filter(|_| room > 0.0) {
                let b = a + room * part;
                ui.slice(centre, outer + lift, thick + lift, [a, b], crate::scene::srgb(*rgb).extend(1.0 - quiet * 0.65).to_array(), Some(view));
                a = b;
            }
            from = to;
        }
        let (head, word) = match over {
            Some(i) => (format!("{:.0}%", shares[i] * 100.0), parts[i].name.clone()),
            None => (count(roll(ui, "donut", total)), unit.to_string()),
        };
        let room = (outer - thick) * 2.0 - ui.px(10.0);
        let word = ui.fit(&word, ui.px(11.0), Font::Text, room);
        for (text, size, tone, top) in [(&head, ui.px(15.0), TEXT, -17.0), (&word, ui.px(11.0), DIM, 1.0)] {
            let w = ui.measure(text, size, Font::Text);
            ui.text_in(text, Rect::new((centre.x - w * 0.5).round(), centre.y + ui.px(top), w, ui.px(16.0)), size, tone, Font::Text, Some(view));
        }
        if let Some(i) = over {
            ui.hint(reach, &parts[i].tip);
        }
        let listed: Vec<String> = parts.iter().zip(&shares).map(|(p, s)| format!("{} {:.0}%", p.name, s * 100.0)).collect();
        ui.describe("usage-donut", Role::Image, format!("Share of {unit} by {}: {}", if by_project { "project" } else { "provider" }, if listed.is_empty() { "none".to_string() } else { listed.join(", ") }), band.intersect(&view));

        let right = |ui: &mut Ui, text: &str, r: f32, at: Rect, tone: [u8; 4]| {
            let w = ui.measure(text, small, Font::Text);
            ui.text_in(text, Rect { x: r - w, w, ..at }, small, tone, Font::Text, Some(view));
        };
        if !by_project {
            let head = Rect::new(view.x, y, view.w, line);
            y += line;
            let tok_r = view.x + view.w;
            let (msg_r, ses_r, share_r) = (tok_r - ui.px(84.0), tok_r - ui.px(148.0), tok_r - ui.px(208.0));
            let pname_w = (view.w * 0.2).max(ui.px(80.0));
            let (pbar_x, pbar_r) = (view.x + pname_w + ui.px(10.0), share_r - ui.px(44.0));
            ui.text_in("Provider", head, small, DIM, Font::Text, Some(view));
            for (word, r) in [("Share", share_r), ("Sessions", ses_r), ("Messages", msg_r), ("Tokens", tok_r)] {
                right(ui, word, r, head, DIM);
            }
            let all = s.sessions.max(1) as f32;
            for (i, p) in s.providers.iter().enumerate() {
                let r = Rect::new(view.x, y, view.w, prow);
                let below = Rect::new(view.x, y + prow - ui.px(6.0), view.w, sub);
                y += block;
                let shown = Rect { h: block, ..r }.intersect(&view);
                if shown.h < 1.0 {
                    continue;
                }
                if ui.hovered(shown) {
                    ui.fill(ui.bleed(shown), ui.px(ROUND), super::HOVER);
                }
                let share = p.sessions as f32 / all;
                let fitted = ui.fit(p.name(), size, Font::Text, pname_w);
                ui.text_in(&fitted, Rect { w: pname_w, ..r }, size, TEXT, Font::Text, Some(view));
                if pbar_r > pbar_x {
                    let track = Rect::new(pbar_x, r.y + ((prow - ui.px(6.0)) * 0.5).round(), pbar_r - pbar_x, ui.px(6.0));
                    if track.within(&view) {
                        ui.fill(track, ui.px(3.0), super::TRACK);
                        share_bar(ui, Rect { w: (track.w * share).max(ui.px(2.0)), ..track }, &p.by);
                    }
                }
                let key = format!("provider:{}", p.id);
                let (sessions, messages, tokens) = (roll(ui, &format!("{key}:sessions"), p.sessions as u64), roll(ui, &format!("{key}:messages"), p.messages as u64), roll(ui, &format!("{key}:tokens"), p.tokens.counted()));
                right(ui, &format!("{:.0}%", share * 100.0), share_r, r, DIM);
                right(ui, &sessions.to_string(), ses_r, r, DIM);
                right(ui, &count(messages), msg_r, r, DIM);
                if p.reported { right(ui, &count(tokens), tok_r, r, TEXT) } else { right(ui, "not reported", tok_r, r, DIM) }
                let [_, pass, fail] = p.fixes;
                let [took, left] = p.hunks;
                let rate = |what: &str, good: usize, all: usize, verb: &str| match all {
                    0 => format!("{what}: no data yet"),
                    _ => format!("{what}: {good} of {all} {verb} ({:.0}%)", good as f32 * 100.0 / all as f32),
                };
                let outcome = format!("{} · {}", rate("Auto-fix CI", pass, pass + fail, "passed"), rate("Diff hunks", took, took + left, "accepted"));
                let fitted = ui.fit(&outcome, small, Font::Text, below.w);
                ui.text_in(&fitted, below, small, DIM, Font::Text, Some(view));
                ui.hint(shown, &provider_tip(p, share));
                let tokens_spoken = if p.reported { format!("{} tokens", count(p.tokens.counted())) } else { "tokens not reported".into() };
                ui.describe(format!("usage-provider:{i}"), Role::Label, format!("{}: {:.0}% of sessions, {}, {}, {tokens_spoken}. {outcome}", p.name(), share * 100.0, plural(p.sessions, "session"), plural(p.messages, "message")), shown);
            }
        } else {
            let head = Rect::new(view.x, y, view.w, line);
            y += line;
            let (tokens_r, sessions_r) = (view.x + view.w, view.x + view.w - ui.px(76.0));
            let name_w = (view.w * 0.34).max(ui.px(90.0));
            let (bar_x, bar_r) = (view.x + name_w + ui.px(10.0), sessions_r - ui.px(64.0));
            ui.text_in("Project", head, small, DIM, Font::Text, Some(view));
            for (word, r, sessions) in [("Sessions", sessions_r, true), ("Tokens", tokens_r, false)] {
                let on = self.by_sessions == sessions;
                let (w, caret) = (ui.measure(word, small, Font::Text), ui.px(14.0));
                let hit = Rect { x: r - w - caret, w: w + caret, ..head }.intersect(&view);
                let lit = on || ui.hovered(hit);
                right(ui, word, r, head, if lit { TEXT } else { DIM });
                if on {
                    let mark = if self.ascending { super::bar::CHEVRON_UP } else { super::bar::CHEVRON_DOWN };
                    ui.text_in(mark, Rect { x: r - w - caret, ..head }, ui.px(9.0), TEXT, Font::Icon, Some(view));
                }
                let order = if self.ascending { "fewest first" } else { "most first" };
                ui.hint(hit, &if on { format!("Sorted by {}, {order}. Click to turn it around", word.to_lowercase()) } else { format!("Sort by {}", word.to_lowercase()) });
                ui.describe(format!("usage-sort:{}", word.to_lowercase()), Role::Button, if on { format!("Sorted by {}, {order}", word.to_lowercase()) } else { format!("Sort by {}", word.to_lowercase()) }, hit);
                if ui.clicked(hit) {
                    (self.by_sessions, self.ascending) = (sessions, on && !self.ascending);
                }
            }
            let total = s.tokens.counted().max(1) as f32;
            let mut order: Vec<&usage::Project> = s.projects.iter().collect();
            if self.by_sessions {
                order.sort_by(|a, b| b.sessions.cmp(&a.sessions));
            }
            if self.ascending {
                order.reverse();
            }
            for (i, p) in order.into_iter().enumerate() {
                let r = Rect::new(view.x, y, view.w, prow);
                y += prow;
                let shown = r.intersect(&view);
                if shown.h < 1.0 {
                    continue;
                }
                if ui.hovered(shown) {
                    ui.fill(ui.bleed(shown), ui.px(ROUND), super::HOVER);
                }
                let share = p.tokens.counted() as f32 / total;
                let name = Rect { w: name_w, ..r };
                let fitted = ui.fit(&crate::privacy::folder(&p.name), size, Font::Text, name_w);
                ui.text_in(&fitted, name, size, TEXT, Font::Text, Some(view));
                if bar_r > bar_x {
                    let track = Rect::new(bar_x, r.y + ((prow - ui.px(6.0)) * 0.5).round(), bar_r - bar_x, ui.px(6.0));
                    if track.within(&view) {
                        ui.fill(track, ui.px(3.0), super::TRACK);
                        share_bar(ui, Rect { w: (track.w * share).max(ui.px(2.0)), ..track }, &p.by);
                    }
                }
                let place = if p.path.is_empty() { crate::privacy::folder(&p.name).into_owned() } else { crate::privacy::place(std::path::Path::new(&p.path)) };
                let (sessions, tokens) = (roll(ui, &format!("{place}:sessions"), p.sessions as u64), roll(ui, &format!("{place}:tokens"), p.tokens.counted()));
                right(ui, &sessions.to_string(), sessions_r, r, DIM);
                right(ui, &count(tokens), tokens_r, r, TEXT);
                ui.hint(shown, &project_tip(p, share));
                ui.describe(format!("usage-project:{i}"), Role::Label, format!("{}: {}, {} tokens, {:.0}% of the total", crate::privacy::folder(&p.name), plural(p.sessions, "session"), count(p.tokens.counted()), share * 100.0), shown);
            }
        }
        ui.scroll_cue(scroll.pos, scroll.content, ui.bleed(view));
        scroll.content += row;
        self.switches += u64::from(pick.is_some_and(|p| p != range));
        self.turns += u64::from(pick.is_some_and(|p| p != range));
        (self.range, self.shown) = (pick.unwrap_or(range), Some((range, version, day, s)));
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, value: u64) -> Part {
        Part { name: name.into(), value, tip: String::new(), bands: vec![(value as u32, 1.0)] }
    }

    #[test]
    fn the_donut_keeps_the_five_largest_and_folds_the_rest_into_other() {
        let all = [("a", 5), ("b", 40), ("c", 0), ("d", 10), ("e", 8), ("f", 7), ("g", 6), ("h", 4)].map(|(n, v)| part(n, v)).into();
        let got = slices(all, 100, "tokens", &[(5, 0.5), (9, 0.5)]);
        assert_eq!(got.iter().map(|p| (p.name.as_str(), p.value)).collect::<Vec<_>>(), [("b", 40), ("d", 10), ("e", 8), ("f", 7), ("g", 6), ("Other", 29)]);
        assert_eq!(got[5].tip, "Other\t29 tokens\na\t5\nh\t4\nTemporary folders\t20");
        assert_eq!(got[5].bands, [(5, 15.0 / 29.0), (9, 10.0 / 29.0), (4, 4.0 / 29.0)], "Other keeps the colours of what it holds");
        assert!(slices(vec![part("a", 3)], 3, "sessions", &[]).len() == 1, "nothing left over means no Other");
    }

    #[test]
    fn the_pointer_finds_its_slice_clockwise_from_the_top_and_only_on_the_ring() {
        let shares = [0.25, 0.25, 0.5];
        let at = |x: f32, y: f32| slice_at(Vec2::new(x, y), 30.0, 50.0, &shares);
        assert_eq!((at(28.0, -28.0), at(28.0, 28.0), at(-40.0, 0.0)), (Some(0), Some(1), Some(2)));
        assert_eq!((at(0.0, -10.0), at(60.0, 0.0)), (None, None), "the hole and the outside belong to no slice");
    }
}
