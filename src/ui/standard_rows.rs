use super::*;
use crate::standards::{self, GROUPS};

pub(super) const HEADING: &str = "Quality rules for apps and pages";
const ALL: [&str; 2] = ["Give agents these quality rules", "When an agent builds or changes an app or web page, Nova also sends it the rules below, so you do not have to ask for even spacing, working buttons, saved input and low processor use. Other work is not affected, and a project's own rules win. Applies to new and resumed chats"];

const THREADS: [&str; 2] = ["Give a coordinator's threads Eco mode and these rules", "The chats a coordinator starts spend fewer tokens (Eco mode) and follow the rules below, even while the switch above is off. A mode you turn on yourself wins. The coordinator also has another chat check visible changes. One that is already running follows this once it restarts"];

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Row {
    All,
    Threads,
    Group(usize),
    Cpu,
    Memory,
}

impl Shell {
    pub(super) fn standard_rows(&self) -> Vec<Row> {
        let more = (0..GROUPS.len()).map(Row::Group).chain([Row::Cpu, Row::Memory]);
        [Row::All, Row::Threads].into_iter().chain(more.filter(|_| self.config.build_standards || self.config.thread_eco)).collect()
    }

    pub(super) fn standard_words(&self, row: Row) -> String {
        match row {
            Row::All => format!("{}\t{} build standards quality", ALL[0], ALL[1]),
            Row::Threads => format!("{}\t{} build standards quality", THREADS[0], THREADS[1]),
            Row::Group(k) => format!("{}\tbuild standards rules {}", GROUPS[k].name, GROUPS[k].tip),
            Row::Cpu => NUMBERS[8].join("\t"),
            Row::Memory => NUMBERS[9].join("\t"),
        }
    }

    pub(super) fn standard_row(&mut self, ui: &mut Ui, row: Row, at: remote_rows::At) {
        let remote_rows::At { label, r, shown, view, picked, .. } = at;
        let (size, small, node) = (ui.px(14.0), ui.px(12.0), ui.access.len());
        let group = if let Row::Group(k) = row { Some(k) } else { None };
        let threads = row == Row::Threads;
        let [name, tip] = group.map_or(if threads { THREADS } else { ALL }, |k| [GROUPS[k].name, GROUPS[k].tip]);
        let on = group.map_or(if threads { self.config.thread_eco } else { self.config.build_standards }, |k| !self.config.standards_off.iter().any(|g| g == GROUPS[k].id));
        if ui.hovered(shown) {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        let named = ui.text_in(name, label, size, TEXT, Font::Text, Some(view));
        let track = switch_track(ui, label.x + label.w, r);
        if track.within(&view) {
            ui.switch(&format!("switch:{name}"), track, on, super::super::KEY);
        }
        ui.describe(group.map_or(if threads { "thread-eco" } else { "standards" }.into(), |k| format!("standards:{}", GROUPS[k].id)), Role::CheckBox, name, shown);
        ui.access[node].value = Some(if on { "on" } else { "off" }.into());
        let mut said = tip;
        let mut chosen = None;
        if let Some(k) = group {
            if ui.time - self.standards_seen.0 > 2.0 {
                self.standards_seen = (ui.time, std::array::from_fn(|k| standards::edited(k).is_some()));
            }
            let mut right = track.x - ui.px(S12);
            let chips = [("Edit", "Opens these rules in your editor. New and resumed chats use what you save"), ("Reset", "Moves your version to the recycle bin and goes back to Nova's rules")];
            for (j, (word, about)) in chips.into_iter().enumerate().take(1 + self.standards_seen.1[k] as usize) {
                let chip = word_chip(ui, word, right, r, view);
                ui.describe(format!("standards-{}:{}", word.to_lowercase(), GROUPS[k].id), Role::Button, format!("{word} {name}"), chip.intersect(&view));
                if ui.hovered(chip.intersect(&view)) {
                    (said, chosen) = (about, Some(j));
                }
                right = chip.x - ui.px(S8);
            }
            if self.standards_seen.1[k] {
                ui.text_in("Edited", Rect { x: label.x + named + ui.px(S8), ..label }, small, DIM, Font::Text, Some(view));
            }
        }
        ui.hint(shown, said);
        match (group, chosen.filter(|_| ui.input.pressed)) {
            _ if !picked => {}
            (Some(k), Some(0)) => {
                self.standards_seen.0 = f32::MIN;
                (self.notice_ok, self.notice) = match standards::editable(k).map(|p| editor::open_at(&p.display().to_string())) {
                    Some(editor::Event::Notice(ok, said)) => (ok, Some(said)),
                    Some(_) => return,
                    None => (false, Some("Could not write the rules file in Nova's settings folder".into())),
                };
            }
            (Some(k), Some(_)) => {
                self.standards_seen.0 = f32::MIN;
                let ok = standards::path(k).is_some_and(|p| crate::platform::recycle(&p));
                (self.notice_ok, self.notice) = (ok, Some(if ok { format!("{name} is back to Nova's rules; your version is in the recycle bin") } else { "Could not move your rules to the recycle bin".into() }));
            }
            (Some(k), None) => {
                let id = GROUPS[k].id;
                match on {
                    true => self.config.standards_off.push(id.into()),
                    false => self.config.standards_off.retain(|g| g != id),
                }
                self.config.save();
            }
            _ => {
                *(if threads { &mut self.config.thread_eco } else { &mut self.config.build_standards }) ^= true;
                self.config.save();
            }
        }
    }
}
