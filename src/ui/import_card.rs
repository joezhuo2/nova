use super::*;
use crate::agents::import::{self, Old};
use crate::ui::BUBBLE;

const CHUNK: usize = 4;

impl Shell {
    pub fn toggle_imports(&mut self, ui: &mut Ui, store: &Store) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.imports && self.open) {
            return (p.closing, self.open) = (true, false);
        }
        if self.importing.0.is_empty() {
            self.import = Some(match self.repos.demo {
                Some(_) => Arc::new(Mutex::new(Some(Vec::new()))),
                None => import::find(self.roots.clone(), self.config.providers.clone(), store.agents.iter().map(|a| a.id.clone()).collect()),
            });
        }
        self.focus_on(ui, "", Panel { imports: true, ..Panel::default() });
    }

    /// The next few sessions of an Import all, so a long list loads over many frames.
    pub(super) fn import_chunk(&mut self) -> Option<Action> {
        let left = self.importing.0.len();
        (left > 0).then(|| Action::ImportSome(self.importing.0.drain(..left.min(CHUNK)).collect()))
    }

    pub(super) fn imports_card(&mut self, ui: &mut Ui, store: &Store, p: &mut Panel, area: Rect, focused: bool) -> Option<Action> {
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(32.0));
        ui.fill(area, ui.px(8.0), BUBBLE);
        let pad = ui.px(8.0);
        let view = Rect::new(area.x + pad, area.y + pad, area.w - pad * 2.0, (area.h - pad * 2.0).max(0.0));
        let list: Option<Vec<Old>> = self.import.as_ref().and_then(|f| f.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| l.iter().filter(|o| store.get(&o.id).is_none()).cloned().collect()));
        let top = Rect { h: row, ..view };
        let (queued, total) = (self.importing.0.len(), self.importing.1);
        let said = match &list {
            _ if queued > 0 => format!("Importing… {} of {total}", total - queued),
            None => "Looking for older sessions…".to_string(),
            Some(l) if l.is_empty() => "No older sessions to import".to_string(),
            Some(l) => inspect::plural(l.len(), "older session"),
        };
        let mut right = top.x + top.w;
        let mut action = None;
        if let Some(l) = list.as_ref().filter(|l| !l.is_empty() && queued == 0) {
            let c = Rect::new(right - ui.px(30.0), top.y + ui.px(5.0), ui.px(30.0), row - ui.px(10.0));
            right = c.x - ui.px(8.0);
            ui.fill(c, ui.px(6.0), if ui.hovered(c) { FROST } else { crate::ui::KEY });
            let icon = ui.px(13.0) * ui.squeeze("import-all", c);
            let iw = ui.measure(EXPORT, icon, Font::Icon);
            ui.text_in(EXPORT, Rect { x: c.x + (c.w - iw) * 0.5, ..c }, icon, TEXT, Font::Icon, Some(view));
            let tip = format!("Import all {}", inspect::plural(l.len(), "session"));
            ui.hint(c, &format!("{tip}\nThey load a few at a time and show up in the scene and the session list"));
            ui.describe("import-all", Role::Button, tip, c);
            if ui.clicked(c) {
                self.importing = (l.clone(), l.len(), false);
            }
        }
        let line = Rect { x: top.x + ui.px(8.0), w: (right - top.x - ui.px(8.0)).max(0.0), ..top };
        if list.is_none() || queued > 0 {
            ui.loading(&said, line, size, DIM, Some(view));
        } else {
            ui.text_in(&said, line, size, DIM, Font::Text, Some(view));
        }
        ui.describe("import-count", Role::Label, said, top);
        let Some(l) = list.filter(|_| queued == 0) else { return None };
        let body = Rect { y: view.y + row, h: (view.h - row).max(0.0), ..view };
        let keyed = focused && !l.is_empty();
        let step = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step != 0 {
            let at = p.row.map_or(if step > 0 { -1 } else { l.len() as i32 }, |r| r as i32);
            let next = (at + step).clamp(0, l.len() as i32 - 1) as usize;
            p.row = Some(next);
            let y = next as f32 * row;
            p.scroll.target = p.scroll.target.clamp(y + row - body.h, y);
        }
        let enter = keyed && ui.key(NamedKey::Enter);
        let now = std::time::SystemTime::now();
        let mut y = ui.scroll_top(&mut p.scroll, body, l.len() as f32 * row);
        for (i, o) in l.iter().enumerate() {
            let r = Rect::new(body.x, y, body.w, row);
            y += row;
            let shown = r.intersect(&body);
            if shown.h < 1.0 {
                continue;
            }
            if ui.hovered(shown) || (focused && p.row == Some(i)) {
                ui.fill(shown, ui.px(7.0), HOVER);
            }
            let who = match o.provider {
                "codex" => "Codex",
                "kiro" => "Kiro",
                _ => "Claude",
            };
            let title = if o.title.is_empty() { "Untitled session".to_string() } else { o.title.clone() };
            let place = crate::config::folder_name(&o.folder).unwrap_or_default();
            let side = format!("{who} · {place} · {} ago", inspect::ago(now.duration_since(o.when).unwrap_or_default().as_secs()));
            let label = Rect { x: r.x + ui.px(8.0), w: r.w - ui.px(16.0), ..r };
            let side_fit = ui.fit(&side, small, Font::Text, label.w * 0.45);
            let sw = ui.measure(&side_fit, small, Font::Text);
            ui.text_in(&side_fit, Rect { x: label.x + label.w - sw, w: sw, ..label }, small, DIM, Font::Text, Some(body));
            let name = Rect { w: (label.w - sw - ui.px(10.0)).max(0.0), ..label };
            let fitted = ui.fit(&title, size, Font::Text, name.w);
            ui.text_in(&fitted, name, size, TEXT, Font::Text, Some(body));
            ui.hint(shown, &format!("{title}\n{side}\nClick to open it in Nova"));
            ui.describe(format!("import:{i}"), Role::Button, format!("{title}, {side}"), shown);
            if ui.clicked(shown) || (enter && p.row == Some(i)) {
                action = Some(Action::Import(o.clone()));
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, body);
        action
    }
}
