use super::*;

const ROWS: f32 = 6.0;
const DWELL: f32 = 0.12;

pub(super) struct FilesCard {
    pub(super) id: String,
    anchor: Rect,
    pub(super) menu: Menu,
    scroll: Scroll,
    rested: f32,
}

impl Shell {
    pub(super) fn changed_files(&mut self, ui: &mut Ui, a: &Agent, t: &Touched, anchor: Rect) {
        if t.files.is_empty() || anchor.w <= 0.0 {
            return;
        }
        ui.describe("changed-files", Role::Button, format!("{} changed, click one in the list to open it", inspect::plural(t.files.len(), "file")), anchor);
        let over = ui.hovered(anchor);
        match &mut self.files_card {
            Some(c) if c.id == a.id => {
                c.anchor = anchor;
                if over && (ui.input.moved || !c.menu.closing) {
                    c.menu.closing = false;
                }
            }
            _ if over && ui.input.moved => self.files_card = Some(FilesCard { id: a.id.clone(), anchor, menu: Menu::default(), scroll: Scroll::default(), rested: 0.0 }),
            _ => {}
        }
    }

    pub(super) fn files_open(&self, id: &str) -> bool {
        self.files_card.as_ref().is_some_and(|c| c.id == id && !c.menu.closing && c.rested >= DWELL)
    }

    pub(super) fn files_card(&mut self, ui: &mut Ui, v: &View) {
        let Some(mut c) = self.files_card.take() else { return };
        let Some(a) = v.store.get(&c.id) else { return };
        let t = v.store.touched(a, self.config.threads_of(&a.id));
        if t.files.is_empty() {
            return;
        }
        let Some(k) = self.panels.iter().rposition(|p| p.aim.as_deref() == Some(a.id.as_str()) && !p.closing) else { return };
        let over = self.sessions.rect.filter(|_| self.sessions_top);
        let hidden = self.veil > 0.5 || ui.input.cursor.is_some_and(|c| self.panels[k + 1..].iter().map(|q| q.rect).chain(over).any(|r| r.contains(c)));
        let p = &mut self.panels[k];
        let (row, edge, pad, gap, size) = (ui.px(ROW_LIST), ui.px(S8), ui.px(S8), ui.px(S8), ui.px(13.0));
        let reach = Rect { y: c.menu.rect.y - gap, h: c.menu.rect.h + gap * 2.0, ..c.menu.rect };
        let near = ui.input.cursor.is_some_and(|p| (!hidden && c.anchor.contains(p)) || (c.menu.t > 0.0 && reach.contains(p)));
        c.rested += ui.dt;
        if c.rested < DWELL {
            if near {
                ui.unsettled = true;
                self.files_card = Some(c);
            }
            return;
        }
        c.menu.closing |= !near;
        let live = !c.menu.closing;
        c.menu.t = (c.menu.t + ui.motion_dt() / if live { BASE } else { -FAST }).clamp(0.0, 1.0);
        if c.menu.done() {
            return;
        }
        let rows: Vec<(&str, String, String)> = t.files.iter().map(|(path, stat)| (*path, Path::new(path).file_name().map_or(path.to_string(), |n| n.to_string_lossy().into_owned()), inspect::counts(*stat))).collect();
        let widest = rows.iter().map(|(_, name, counts)| ui.measure(name, size, Font::Text) + ui.measure(counts, size, Font::Text)).fold(0.0, f32::max);
        let mark = if t.by.is_empty() { 0.0 } else { gap + ui.px(12.0) };
        let w = (widest + gap + mark + (edge + pad) * 2.0).clamp(ui.px(160.0), ui.px(360.0)).round();
        let h = (rows.len() as f32).min(ROWS) * row + edge * 2.0;
        let e = bezier(EASE, c.menu.t);
        let above = c.anchor.y + c.anchor.h * 0.5 > ui.size.y * 0.5;
        let drop = (1.0 - e) * gap;
        let top = if above { c.anchor.y - gap - h + drop } else { c.anchor.y + c.anchor.h + gap - drop };
        let x = (c.anchor.x - edge - pad).min(ui.size.x - w - edge).max(edge);
        let r = Rect::new(x.round(), top.round(), w, h);
        c.menu.rect = r;
        ui.popup(r, ui.px(ROUND_CARD), e);
        ui.occlude(r);
        let alpha = ui.alpha;
        ui.alpha *= e;
        let view = Rect::new(r.x + edge, r.y + edge, w - edge * 2.0, h - edge * 2.0);
        let mut y = ui.scroll_top(&mut c.scroll, view, rows.len() as f32 * row);
        for (i, (path, name, _)) in rows.iter().enumerate() {
            let whole = Rect::new(view.x, y, view.w, row);
            let shown = whole.intersect(&view);
            y += row;
            if shown.h < 1.0 {
                continue;
            }
            let hot = live && ui.hovered(shown);
            if hot {
                ui.fill(shown, ui.px(ROUND_CARD) - edge, HOVER);
            }
            let (counts, room) = &ui.counted_in(&format!("changed-file:{}:{path}", a.id), [t.files[path].added as f64, t.files[path].removed as f64], |[x, y]| inspect::counts(crate::agents::FileStat { added: x as u32, removed: y as u32 }));
            let wide = ui.measure(room, size, Font::Text);
            let name = ui.fit(name, size, Font::Text, (view.w - pad * 2.0 - wide - gap - mark).max(0.0));
            let end = ui.text_in(&name, Rect { x: whole.x + pad, ..whole }, size, TEXT, Font::Text, Some(shown));
            ui.text_in(counts, Rect { x: whole.x + pad + end + gap, ..whole }, size, DIM, Font::Text, Some(shown));
            let by = t.whose(a, path);
            if by.is_some() {
                ui.text_in(inspect::SHARED, Rect { x: whole.x + whole.w - pad - ui.px(12.0), ..whole }, ui.px(12.0), DIM, Font::Icon, Some(shown));
            }
            if !live {
                continue;
            }
            let rel = Path::new(path).strip_prefix(&a.folder).map_or(path.to_string(), |p| p.display().to_string());
            let by = by.map_or(String::new(), |by| format!("\n{by}"));
            ui.hint_beside(shown, &format!("{rel}{by}"));
            ui.describe(format!("changed-file:{i}"), Role::Button, format!("{rel} {counts}{}", by.replace('\n', ", ")), shown);
            if ui.clicked(shown) {
                p.goto = Some((path.to_string(), t.line(path)));
                p.expanded = true;
                c.menu.closing = true;
            }
        }
        ui.scroll_cue(c.scroll.pos, c.scroll.content, view);
        ui.alpha = alpha;
        self.files_card = Some(c);
    }
}
