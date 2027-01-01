use super::*;

pub(super) fn place(grid: &mut Vec<Vec<String>>, id: String) -> Option<String> {
    if grid.len() < GRID[0] {
        grid.push(vec![id]);
        return None;
    }
    if let Some(c) = grid.iter_mut().find(|c| c.len() < GRID[1]) {
        c.push(id);
        return None;
    }
    Some(std::mem::replace(grid.last_mut()?.last_mut()?, id))
}

pub(super) fn moved(open: &[Vec<String>], id: &str, target: &str, z: Vec2) -> Result<Vec<Vec<String>>, String> {
    let mut grid: Vec<Vec<String>> = open.iter().map(|col| col.iter().filter(|x| *x != id).cloned().collect()).filter(|col: &Vec<String>| !col.is_empty()).collect();
    let (ci, ri) = grid.iter().enumerate().find_map(|(ci, col)| Some((ci, col.iter().position(|x| x == target)?))).ok_or(String::new())?;
    if z == Vec2::ZERO && open.iter().flatten().any(|x| x == id) {
        let swap = |x: &String| if x == id { target.into() } else if x == target { id.into() } else { x.clone() };
        return Ok(open.iter().map(|col| col.iter().map(swap).collect()).collect());
    } else if z == Vec2::ZERO {
        grid[ci][ri] = id.into();
    } else if z.x != 0.0 && grid.len() >= GRID[0] {
        return Err(format!("Split view holds {} columns", GRID[0]));
    } else if z.x != 0.0 {
        grid.insert(ci + (z.x > 0.0) as usize, vec![id.into()]);
    } else if grid[ci].len() >= GRID[1] {
        return Err(format!("A column holds {} chats", GRID[1]));
    } else {
        grid[ci].insert(ri + (z.y > 0.0) as usize, id.into());
    }
    Ok(grid)
}

pub(super) fn zone_at(cell: Rect, c: Vec2) -> Vec2 {
    let f = Vec2::new((c.x - cell.x) / cell.w.max(1.0), (c.y - cell.y) / cell.h.max(1.0)) - 0.5;
    if f.abs().max_element() < 0.25 {
        Vec2::ZERO
    } else if f.x.abs() >= f.y.abs() {
        Vec2::new(f.x.signum(), 0.0)
    } else {
        Vec2::new(0.0, f.y.signum())
    }
}

impl Shell {
    pub(super) fn settle(&mut self, ui: &mut Ui, store: &Store) {
        if !std::mem::replace(&mut self.grid_loaded, true) {
            self.grid = self.sessions.grid();
            self.widths = self.sessions.widths().unwrap_or(self.widths);
            self.restore = self.grid.iter().flatten().cloned().collect();
            self.grid_wait = 30.0;
        }
        self.grid_wait -= ui.dt;
        let chats = |s: &Shell| -> Vec<String> { s.panels.iter().filter(|p| !p.closing && !p.card()).filter_map(|p| p.spot().map(String::from)).collect() };
        let open = chats(self);
        self.sown -= ui.dt;
        if self.panels.iter().any(|p| p.slotted && p.sent && p.closing) && self.grid.iter().flatten().any(|x| x == FRESH) {
            self.sown = SOWN;
        }
        if self.sown > 0.0 && !open.iter().any(|id| id == FRESH) {
            let made = open.iter().find(|id| !self.grid.iter().flatten().any(|x| x == *id));
            if let Some((seat, id)) = self.grid.iter_mut().flatten().find(|x| *x == FRESH).zip(made) {
                (*seat, self.sown) = (id.clone(), 0.0);
            }
        }
        for id in std::mem::take(&mut self.restore) {
            if open.contains(&id) {
            } else if store.get(&id).is_some() {
                self.open_aimed(ui, id);
            } else if self.grid_wait > 0.0 {
                self.restore.push(id);
            }
        }
        let (open, waiting) = (chats(self), self.restore.clone());
        let sown = self.sown > 0.0;
        for id in self.grid.iter().flatten().filter(|id| *id != FRESH && !open.contains(id) && !waiting.contains(id)) {
            self.shut.retain(|x| x != id);
            self.shut.push(id.clone());
        }
        self.shut.drain(..self.shut.len().saturating_sub(SHUT));
        self.grid.iter_mut().for_each(|c| c.retain(|id| open.contains(id) || waiting.contains(id) || (sown && id == FRESH)));
        self.grid.retain(|c| !c.is_empty());
        let known: Vec<String> = self.grid.iter().flatten().cloned().collect();
        let adopt = std::mem::take(&mut self.adopt);
        for id in open.iter().filter(|id| !known.contains(id)) {
            let adopt = adopt || self.regain.take_if(|r| r == id).is_some();
            let seat = self.pane.clone().filter(|_| !adopt).and_then(|a| self.grid.iter().enumerate().find_map(|(c, col)| Some((c, col.iter().position(|x| *x == a)?))));
            let out = match seat {
                Some((c, r)) => Some(std::mem::replace(&mut self.grid[c][r], id.clone())),
                None => place(&mut self.grid, id.clone()),
            };
            if let Some(p) = out.and_then(|gone| self.panels.iter_mut().find(|p| p.spot() == Some(gone.as_str()))) {
                p.closing = true;
                self.away.extend(p.aim.clone().filter(|_| p.pinned).map(|id| (id, true)));
            }
        }
        let ids: Vec<String> = self.grid.iter().flatten().cloned().collect();
        self.pane = self.panels.iter().rev().filter(|p| !p.closing && !p.card()).filter_map(|p| p.spot().map(String::from)).find(|id| ids.contains(id));
        if let Some(id) = self.pane.clone().filter(|id| id != FRESH && self.restore.is_empty() && self.trail.get(self.trail_at) != Some(id)) {
            self.trail.truncate(self.trail_at + 1);
            self.trail.push(id);
            self.trail.drain(..self.trail.len().saturating_sub(TRAIL));
            self.trail_at = self.trail.len() - 1;
        }
        let chats: Vec<Vec<String>> = self.grid.iter().map(|c| c.iter().filter(|id| *id != FRESH).cloned().collect()).filter(|c: &Vec<String>| !c.is_empty()).collect();
        self.sessions.keep_grid(&chats);
        if self.console_t >= 1.0 && self.restore.is_empty() && !self.config.first_run && self.panels.iter().all(|p| p.closing || (p.side() && !self.cramped)) {
            self.open_prompt(ui, "");
        }
        if !self.open {
            if let Some(i) = self.panels.iter().rposition(|p| !p.closing) {
                let top = self.panels.remove(i);
                self.panels.push(top);
                self.open = true;
            }
        }
    }

    pub(super) fn pages(&self, back: bool) -> Vec<usize> {
        let here = self.pane.as_ref() == self.trail.get(self.trail_at);
        let all: Vec<usize> = if back { (0..self.trail.len().min(self.trail_at + !here as usize)).rev().collect() } else { (self.trail_at + 1..self.trail.len()).collect() };
        all.into_iter().filter(|&i| self.pane.as_ref() != Some(&self.trail[i])).collect()
    }

    pub(super) fn page(&mut self, ui: &mut Ui, store: &Store, back: bool) -> Option<Action> {
        let to = self.pages(back).into_iter().find(|&i| self.kept(store, &self.trail[i]))?;
        self.trail_at = to;
        self.bring(ui, store, self.trail[to].clone())
    }

    pub(super) fn reopen(&mut self, ui: &mut Ui, store: &Store) -> Option<Action> {
        while let Some(id) = self.shut.pop() {
            if !self.grid.iter().flatten().any(|x| *x == id) && self.kept(store, &id) {
                self.regain = self.pane.as_ref().filter(|p| *p != FRESH).map(|_| id.clone());
                return self.bring(ui, store, id);
            }
        }
        None
    }

    pub(super) fn kept(&self, store: &Store, id: &str) -> bool {
        store.get(id).is_some() || (!self.pilot.demo && crate::agents::chats::get(id).is_some())
    }

    pub(super) fn bring(&mut self, ui: &mut Ui, store: &Store, id: String) -> Option<Action> {
        if store.get(&id).is_none() {
            return Some(Action::Open(id));
        }
        self.open_aimed(ui, id);
        None
    }

    pub(super) fn dock(&mut self, ui: &mut Ui, store: &Store) {
        if let Some((f, to, _)) = self.field.filter(|_| self.compose && ui.input.pressed && self.shown.is_empty()) {
            let own = Rect::new(f.x.min(to.x), f.y - ui.px(24.0), f.w.max(to.w), f.h + ui.px(24.0));
            self.compose = ui.input.cursor.is_none_or(|c| own.contains(c));
        }
        self.berths.clear();
        (self.aimed, self.ghost) = (None, None);
        if self.divide.is_some() && !ui.input.down {
            self.divide = None;
            self.config.save();
        }
        if let Some((id, from)) = self.lift.clone() {
            if !ui.input.down {
                self.lift = None;
                self.sessions.dropped = self.sessions.drag.take();
            } else if ui.input.cursor.is_some_and(|c| c.distance(from) > ui.px(8.0)) {
                self.sessions.drag = Some(id);
            }
        }
        let held = self.sessions.drag.clone().or_else(|| self.sessions.dropped.clone());
        self.shift = if held.is_some() { 0.5 } else { (self.shift - ui.dt).max(0.0) };
        (self.column, self.main, self.sessions.dock, self.span) = (None, None, None, ui.size.x);
        let console = self.console();
        if console != self.was_console {
            self.was_console = console;
            (self.adopt, self.sessions.open) = (console, console || self.sessions.pinned);
            self.panels.iter_mut().for_each(|p| p.slotted &= console);
            let away = std::mem::take(&mut self.away);
            if console {
                self.restore.extend(away.into_iter().map(|a| a.0));
                (self.grid_wait, self.stack_back) = (30.0, true);
            } else {
                self.trim_sides(1, "");
                let back = away.into_iter().filter(|a| a.1).map(|a| a.0);
                self.reopen = Some((self.reopen.take().map_or(Vec::new(), |r| r.0).into_iter().chain(back).collect(), 30.0));
            }
        }
        if !console && self.console_t <= 0.0 {
            return;
        }
        let (gap, edge, top, bottom) = (ui.px(8.0), ui.px(12.0), ui.px(super::super::CAPTION), ui.size.y - ui.px(64.0));
        let side = Rect::new(edge, top, ui.px(self.widths[0]).min(ui.size.x * 0.45).max(ui.px(200.0)).round(), ui.size.y - top - edge);
        let left = ((side.w + gap) * self.sessions.shown).round();
        let beside = ui.size.x - edge * 2.0 - left >= self.bar_total;
        let side = if beside { side } else { Rect { h: bottom - top, ..side } };
        self.sessions.dock = Some(side);
        self.span = ui.size.x + if beside { left * ui.flat } else { 0.0 };
        let mut main = Rect::new(edge + left, top, ui.size.x - edge * 2.0 - left, bottom - top);
        if console {
            self.stack_sides(ui, if beside { side.h } else { main.h });
        }
        let swap = self.panels.iter().any(|p| p.side() && p.closing) && self.panels.iter().any(|p| p.side() && !p.closing);
        let column = if swap { 1.0 } else { self.panels.iter().filter(|p| p.side()).map(|p| p.open_t).fold(0.0, f32::max) };
        let mut sashes = Vec::new();
        let least = ui.px(300.0);
        let column_w = |room: f32| ui.px(self.widths[1]).min(room * 0.6).min(room - least - gap).max(ui.px(240.0)).round();
        let across = ui.size.x - edge * 2.0;
        let listed = across - (side.w + gap).round();
        let both = console && self.panels.iter().any(|p| p.side() && !p.closing) && self.panels.iter().any(|p| p.spot().is_some() && !p.card() && !p.closing);
        let tight = both && listed - column_w(listed) - gap < least;
        if self.tucked && self.sessions.open {
            self.tucked = false;
            self.panels.iter_mut().filter(|p| tight && p.side()).for_each(|p| p.closing = true);
        } else if tight && self.sessions.open {
            (self.tucked, self.sessions.open) = (true, false);
        } else if self.tucked && !tight {
            (self.tucked, self.sessions.open) = (false, console);
        }
        let mut rest = if self.sessions.open { listed } else { across };
        let taken = column_w(rest) + gap;
        self.cramped = rest - taken < ui.px(300.0);
        if self.panels.iter().any(|p| p.side() && !p.closing) {
            rest -= taken;
        }
        if self.sessions.shown >= 1.0 {
            sashes.push(((0, 0, 0), Rect::new(side.x + side.w - ui.px(3.0), side.y, gap + ui.px(6.0), side.h), [self.widths[0], 0.0]));
        }
        if column > 0.0 {
            let w = column_w(main.w);
            let drop = beside && main.w - w - gap >= self.bar_total;
            let cell = Rect::new(main.x + main.w - (w * column).round(), main.y, w, if drop { ui.size.y - top - edge } else { main.h });
            self.column = Some(cell);
            main.w -= ((w + gap) * column).round();
            if drop {
                self.span -= (w + gap) * column * ui.flat;
            }
            if column >= 0.99 {
                sashes.push(((1, 0, 0), Rect::new(cell.x - gap - ui.px(3.0), cell.y, gap + ui.px(6.0), cell.h), [self.widths[1], 0.0]));
            }
            if !self.stack.is_empty() {
                let (down, all) = (cell.h - gap * (self.stack.len() - 1) as f32, self.stack.iter().map(|s| s.1).sum::<f32>());
                let mut y = cell.y;
                self.stack_cells = self.stack.iter().map(|s| {
                    let (h, at) = (down * s.1 / all, y);
                    y += h + gap;
                    Rect { y: at.round(), h: h.round(), ..cell }
                }).collect();
                for (i, pair) in self.stack_cells.windows(2).enumerate() {
                    sashes.push(((4, i, 0), Rect::new(cell.x, pair[0].y + pair[0].h - ui.px(3.0), cell.w, gap + ui.px(6.0)), [down * self.stack[i].1 / all, down * self.stack[i + 1].1 / all]));
                }
            }
        }
        self.main = Some(main);
        if console {
            self.settle(ui, store);
        }
        let open: Vec<&str> = self.panels.iter().filter(|p| !p.closing && !p.card()).filter_map(|p| p.spot()).chain((self.sown > 0.0).then_some(FRESH)).collect();
        let cols: Vec<Vec<String>> = self.grid.iter().map(|c| c.iter().filter(|id| open.contains(&id.as_str())).cloned().collect::<Vec<_>>()).filter(|c| !c.is_empty()).collect();
        if cols.is_empty() || self.pane.as_deref().is_none_or(|id| id == FRESH) {
            self.low_h = 0.0;
        }
        if self.shares.len() != cols.len() || self.shares.iter().zip(&cols).any(|(s, c)| s.1.len() != c.len()) {
            self.shares = cols.iter().map(|c| (1.0, vec![1.0; c.len()])).collect();
        }
        let low = self.low_h;
        let [lane_x, lane_w] = self.lane.unwrap_or([main.x, main.w]);
        let wide = lane_w.min(ui.px(inspect::READING + (S24 - CARD_GLASS) * 2.0));
        let slot = Rect::new((lane_x + (lane_w - wide) * 0.5).round(), main.y + main.h - low, wide, low);
        let area = Rect { h: main.h - low - gap, ..main };
        let across = area.w - gap * cols.len().saturating_sub(1) as f32;
        let sum: f32 = self.shares.iter().map(|s| s.0).sum();
        let grip = ui.px(3.0);
        let lay = |area: Rect, cols: &[Vec<String>], shares: &[(f32, Vec<f32>)]| {
            let (mut cells, mut sashes) = (Vec::new(), Vec::new());
            let across = area.w - gap * cols.len().saturating_sub(1) as f32;
            let sum: f32 = shares.iter().map(|s| s.0).sum();
            let mut x = area.x;
            for (c, col) in cols.iter().enumerate() {
                let cw = across * shares[c].0 / sum;
                let down = area.h - gap * (col.len() - 1) as f32;
                let rows: f32 = shares[c].1.iter().sum();
                let mut y = area.y;
                for (r, id) in col.iter().enumerate() {
                    let ch = down * shares[c].1[r] / rows;
                    let cell = Rect::new(x.round(), y.round(), cw.round(), ch.round());
                    cells.push((id.clone(), cell));
                    if r + 1 < col.len() {
                        sashes.push(((3, c, r), Rect::new(cell.x, cell.y + cell.h - grip, cell.w, gap + grip * 2.0), [ch, down * shares[c].1[r + 1] / rows]));
                    }
                    y += ch + gap;
                }
                if c + 1 < cols.len() {
                    sashes.push(((2, c, 0), Rect::new(x + cw - grip, area.y, gap + grip * 2.0, area.h), [cw, across * shares[c + 1].0 / sum]));
                }
                x += cw + gap;
            }
            (cells, sashes)
        };
        let (cells, between) = lay(area, &cols, &self.shares);
        let still = lay(Rect { w: rest, ..area }, &cols, &self.shares).0;
        sashes.extend(between);
        for ((id, cell), (_, goal)) in cells.into_iter().zip(still) {
            let slot = (id != FRESH && self.pane.as_deref() == Some(id.as_str())).then_some(slot);
            self.berths.insert(id, Berth { cell, slot, rest: goal.w });
        }
        if let Some((id, c)) = held.zip(ui.input.cursor).filter(|_| console) {
            let over = self.berths.iter().find(|(k, b)| b.cell.contains(c) && **k != id).map(|(k, b)| (k.clone(), b.cell, zone_at(b.cell, c)));
            if let Some((_, cell, z)) = over.as_ref().filter(|_| self.ghost_at.w == 0.0) {
                self.ghost_at = Rect::new(cell.x + (cell.w - 1.0) * z.x.max(0.0), cell.y + (cell.h - 1.0) * z.y.max(0.0), if z.x == 0.0 { cell.w } else { 1.0 }, if z.y == 0.0 { cell.h } else { 1.0 });
            }
            self.aimed = over.map(|(k, _, z)| (k, z));
            if let Some(Ok(grid)) = self.aimed.as_ref().map(|(target, z)| moved(&cols, &id, target, *z)) {
                let even: Vec<(f32, Vec<f32>)> = grid.iter().map(|c| (1.0, vec![1.0; c.len()])).collect();
                let same = self.shares.len() == grid.len() && self.shares.iter().zip(&grid).all(|(s, c)| s.1.len() == c.len());
                for (k, cell) in lay(area, &grid, if same { &self.shares } else { &even }).0 {
                    if k == id {
                        self.ghost = Some(cell);
                    }
                    if let Some(b) = self.berths.get_mut(&k) {
                        (b.cell, b.rest) = (cell, cell.w);
                    }
                }
            }
        }
        if self.veil > 0.5 {
            sashes.retain(|s| s.0.0 < 2 || s.0.0 == 4);
        }
        let busy = ui.flat < 1.0 || self.zoomed() || self.config.first_run || self.sessions.drag.is_some() || self.panels.iter().any(|p| p.card() && !p.side() && !p.closing);
        let Some(at) = ui.input.cursor.filter(|_| !busy) else {
            self.sash = None;
            return;
        };
        if self.sash.is_some() && !ui.input.down {
            self.sash = None;
            self.sessions.keep_widths(self.widths);
            self.sessions.keep_sides(&self.stack);
        }
        if self.sash.is_none() && ui.input.pressed {
            if let Some((key, _, from)) = sashes.iter().find(|s| s.1.contains(at)) {
                self.sash = Some((*key, at, *from));
                ui.input.pressed = false;
                if key.0 == 2 {
                    self.shares.iter_mut().for_each(|s| s.0 *= across / sum);
                } else if key.0 == 3 {
                    let down = area.h - gap * (cols[key.1].len() - 1) as f32;
                    let rows: f32 = self.shares[key.1].1.iter().sum();
                    self.shares[key.1].1.iter_mut().for_each(|s| *s *= down / rows);
                } else if key.0 == 4 {
                    let scale = from[0] / self.stack[key.1].1;
                    self.stack.iter_mut().for_each(|s| s.1 *= scale);
                }
            }
        }
        let held = self.sash.map(|s| s.0);
        if let Some(((kind, c, r), from, [a, b])) = self.sash {
            let moved = at - from;
            let between = |d: f32, least: f32| (a + d).clamp(least.min(a), (a + b - least).max(a));
            match kind {
                0 => self.widths[0] = (a + moved.x / ui.scale).clamp(200.0, (ui.size.x * 0.45 / ui.scale).max(200.0)),
                1 => self.widths[1] = (a - moved.x / ui.scale).clamp(300.0, ((main.w + ui.px(self.widths[1])) * 0.6 / ui.scale).max(300.0)),
                2 => {
                    let w = between(moved.x, ui.px(240.0));
                    (self.shares[c].0, self.shares[c + 1].0) = (w, a + b - w);
                }
                4 if c + 1 < self.stack.len() => {
                    let h = between(moved.y, ui.px(140.0));
                    (self.stack[c].1, self.stack[c + 1].1) = (h, a + b - h);
                }
                4 => {}
                _ => {
                    let h = between(moved.y, ui.px(140.0));
                    (self.shares[c].1[r], self.shares[c].1[r + 1]) = (h, a + b - h);
                }
            }
        }
        if let Some((key, r, _)) = sashes.iter().find(|s| held.map_or(s.1.contains(at), |h| h == s.0)) {
            self.sash_line(ui, *r, key.0 < 3, held.is_some());
        }
    }

    pub(super) fn trim_sides(&mut self, room: usize, but: &str) {
        let mut open: Vec<usize> = (0..self.panels.len()).filter(|&i| self.panels[i].side() && !self.panels[i].closing && self.panels[i].kind() != but).collect();
        open.sort_by_key(|&i| self.stack.iter().position(|s| s.0 == self.panels[i].kind()).unwrap_or(SIDES));
        while open.len() > room {
            let out = open.remove(open.iter().position(|&i| !self.panels[i].pinned).unwrap_or(0));
            self.panels[out].closing = true;
            self.open &= out + 1 != self.panels.len();
        }
    }

    pub(super) fn stack_sides(&mut self, ui: &mut Ui, tall: f32) {
        let gap = ui.px(8.0);
        self.stack_room = (((tall + gap) / (ui.px(SIDE_LOW) + gap)) as usize).clamp(1, SIDES);
        if std::mem::take(&mut self.stack_back) {
            let (closing, open) = (self.panels.iter().map(|p| p.closing).collect::<Vec<_>>(), self.open);
            self.stack = self.sessions.sides();
            for (kind, _) in self.stack.clone() {
                if !self.panels.iter().any(|p| p.kind() == kind && !p.closing) {
                    match kind {
                        "dashboard" => self.toggle_dashboard(ui),
                        _ => self.open_notes(ui),
                    }
                }
            }
            self.panels.iter_mut().zip(&closing).filter(|(p, _)| !p.side()).for_each(|(p, c)| p.closing = *c);
            if !closing.is_empty() {
                self.panels.rotate_left(closing.len());
                self.open = open;
            }
        }
        self.trim_sides(self.stack_room, "");
        let was: Vec<&str> = self.stack.iter().map(|s| s.0).collect();
        let open: Vec<&'static str> = self.panels.iter().filter(|p| p.side() && !p.closing).map(|p| p.kind()).collect();
        let mut stack = self.stack.clone();
        stack.retain(|s| open.contains(&s.0));
        for kind in open {
            if !stack.iter().any(|s| s.0 == kind) {
                let share = if stack.is_empty() { 1.0 } else { stack.iter().map(|s| s.1).sum::<f32>() / stack.len() as f32 };
                stack.push((kind, share));
            }
        }
        if !was.iter().eq(stack.iter().map(|s| &s.0)) {
            if !was.is_empty() && !stack.is_empty() {
                self.shift = 0.5;
            }
            self.sash = self.sash.take().filter(|s| s.0.0 != 4);
            self.stack = stack;
            self.sessions.keep_sides(&self.stack);
        }
    }

    pub(super) fn side_cell(&self, kind: &str) -> Option<Rect> {
        self.stack.iter().position(|s| s.0 == kind).and_then(|i| self.stack_cells.get(i)).copied()
    }

    pub(super) fn sash_line(&mut self, ui: &mut Ui, r: Rect, upright: bool, held: bool) {
        let unit = ui.px(1.0);
        self.resize = if upright { Vec2::X } else { Vec2::Y };
        let line = if upright { Rect::new((r.x + r.w * 0.5 - unit).round(), r.y + ui.px(S12), unit * 2.0, r.h - ui.px(S24)) } else { Rect::new(r.x + ui.px(S12), (r.y + r.h * 0.5 - unit).round(), r.w - ui.px(S24), unit * 2.0) };
        ui.fill(line, unit, if held { super::super::SASH_HELD } else { super::super::SASH });
    }

    pub(super) fn aside(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, a: &Agent, touched: &Touched, mut view: Rect, focused: bool) -> Option<Action> {
        let side = chrome_view::switch(ui, self.previews.pages.entry(a.id.clone()).or_default(), a.web.is_some(), &self.previews.phones, &mut view);
        match (side, &a.web) {
            (chrome_view::Show::Chrome, Some(web)) => return self.chrome_side(ui, v, a, web, view),
            (chrome_view::Show::Simulator, _) => {
                self.simulator_side(ui, a, view);
                return None;
            }
            _ => {}
        }
        let mut action = None;
        let light = ui.light > 0.5;
        if focused && cfg!(windows) && shortcut(ui, self.config.key("markup")) {
            let tab = self.previews.page(&a.id).tab();
            tab.mark(!tab.marking());
        }
        let fresh = !self.previews.page(&a.id).started;
        let boxed = ui.runs.iter().filter(|b| fresh && b.chat == a.id).map(run_box::RunBox::text);
        let term = self.terms.get(&a.id).and_then(|t| t.as_ref().ok()).filter(|_| fresh).map(crate::term::Term::text).into_iter().chain(boxed).reduce(|a, b| a + "\n" + &b);
        let shells: Vec<&crate::agents::Task> = a.tasks.iter().filter(|t| t.kind.contains("bash") || t.kind.contains("shell")).collect();
        let found = term.as_deref().and_then(crate::preview::dev_url).or_else(|| shells.iter().rev().find_map(|t| self.task_output.get(&t.id).and_then(|o| crate::preview::dev_url(o)))).or_else(|| a.served.clone()).filter(|_| fresh);
        let page = self.previews.page(&a.id);
        if found.is_none() && fresh && !shells.is_empty() && ui.time - page.asked > 2.0 {
            page.asked = ui.time;
            action = Some(Action::TaskOutput(a.id.clone(), shells[(ui.time as usize / 2) % shells.len()].id.clone()));
        }
        let (mut said, close) = (None, format!("Close the preview ({})", self.config.key("preview")));
        let source = super::super::preview_tab::tab(ui, &mut self.previews, a, touched, view, focused, found, &close, self.config.key("markup"), &mut said);
        let page = self.previews.page(&a.id);
        if focused && page.tab().marking() && ui.key(NamedKey::Escape) {
            page.tab().mark(false);
        }
        page.marks(&mut p.marks, light);
        if let Some((ok, text)) = said {
            (self.notice_ok, self.notice) = (ok, Some(text));
        }
        if let Some(path) = source {
            p.show(2);
            self.show_file(ui, p, &a.folder, Some(path));
        }
        action
    }

    pub(super) fn split(&mut self, ui: &mut Ui, store: &Store) {
        let dropped = self.sessions.dropped.take();
        let folder = dropped.as_ref().and_then(|_| self.sessions.plus.take());
        let (Some(id), Some(c)) = (self.sessions.drag.clone().or(dropped.clone()), ui.input.cursor) else {
            self.ghost_at = Rect::default();
            return;
        };
        if !self.console() {
            return;
        }
        let title = match store.get(&id) {
            Some(a) => privacy::agent(a).into_owned(),
            None if id == FRESH => self.sessions.plus.as_ref().or(folder.as_ref()).and_then(|f| crate::config::folder_shown(f)).map_or("New chat".into(), |f| format!("New chat in {f}")),
            None => String::new(),
        };
        let title = ui.fit(if title.is_empty() { "Untitled session" } else { &title }, ui.px(12.0), Font::Text, ui.px(220.0));
        let wide = ui.measure(&title, ui.px(12.0), Font::Text) + ui.px(S16);
        let chip = Rect::new((c.x + ui.px(S16)).min(ui.size.x - wide - ui.px(8.0)), c.y + ui.px(S12), wide, ui.px(ROW_LIST));
        let hit = self.aimed.clone().or_else(|| self.berths.iter().find(|(k, b)| b.cell.contains(c) && **k != id).map(|(k, b)| (k.clone(), zone_at(b.cell, c))));
        let empty = self.main.filter(|m| self.berths.is_empty() && m.contains(c));
        match self.ghost.or(empty) {
            Some(to) => {
                self.ghost_at = if self.ghost_at.w == 0.0 { to } else { self.ghost_at.toward(&to, 1.0 - (-18.0 * ui.motion_dt()).exp()) };
                let [r, g, b] = super::super::RAISED;
                ui.fill(self.ghost_at, ui.px(12.0), [r, g, b, 0.6]);
                ui.outline(self.ghost_at, ui.px(ROUND_CARD), super::super::DROP);
            }
            None => self.ghost_at = Rect::default(),
        }
        ui.popup(chip, ui.px(8.0), 1.0);
        ui.occlude(chip);
        ui.text_in(&title, Rect { x: chip.x + ui.px(S8), ..chip }, ui.px(12.0), TEXT, Font::Text, None);
        if dropped.is_none() {
            return;
        }
        let Some((target, z)) = hit else {
            if empty.is_some() && id == FRESH {
                self.sessions.fresh = folder;
            } else if empty.is_some() {
                self.open_aimed(ui, id);
            }
            return;
        };
        let shown: Vec<Vec<String>> = self.grid.iter().map(|c| c.iter().filter(|x| !self.restore.contains(x)).cloned().collect()).collect();
        let full = moved(&self.grid, &id, &target, z).is_err();
        match moved(if full { &shown } else { &self.grid }, &id, &target, z) {
            Ok(grid) => {
                self.grid = grid;
                if full {
                    self.restore.clear();
                }
            }
            Err(e) => {
                if !e.is_empty() {
                    (self.notice_ok, self.notice) = (false, Some(e));
                }
                return;
            }
        }
        if let Some(p) = self.panels.iter_mut().find(|p| z == Vec2::ZERO && p.spot() == Some(target.as_str()) && !self.grid.iter().flatten().any(|x| *x == target)) {
            p.closing = true;
        }
        if id == FRESH {
            if let Some(f) = folder {
                self.config.set_folder(Some(f).filter(|f| !f.as_os_str().is_empty()));
                self.config.save();
            }
            self.open_prompt(ui, "");
            self.panels.last_mut().expect("the prompt just opened").slotted = true;
            self.veil = 0.0;
        } else if !self.panels.iter().any(|p| !p.closing && p.aim.as_deref() == Some(id.as_str())) {
            self.open_aimed(ui, id);
        }
    }

    pub(super) fn welcome(&mut self, ui: &mut Ui) {
        const LAYOUTS: [(&str, &str, &str); 3] = [("orbit", "Orbit", "Agents as strands of light in space"), ("console", "Console", "A flat window with a sidebar and panes"), ("vault", "Vault", "Your long-term notes as stars")];
        let back = ui.key(NamedKey::ArrowLeft);
        if back || ui.key(NamedKey::ArrowRight) || ui.key(NamedKey::Tab) {
            self.choice = (self.choice + if back { 2 } else { 1 }) % 3;
        }
        let mut done = ui.key(NamedKey::Enter);
        ui.input.keys.clear();
        let all = Rect::new(0.0, 0.0, ui.size.x, ui.size.y);
        ui.fill(all, 0.0, veil(super::super::SCRIM, 0.5));
        let (w, h, pad) = (ui.px(760.0).min(ui.size.x - ui.px(24.0)), ui.px(384.0), ui.px(S24));
        let card = Rect::new(((ui.size.x - w) * 0.5).round(), ((ui.size.y - h) * 0.5).round(), w, h);
        ui.popup(card, ui.px(ROUND_CARD), 1.0);
        ui.occlude(card);
        ui.hits.push(all);
        ui.text("Choose a layout", Vec2::new(card.x + pad, card.y + ui.px(24.0)), ui.px(16.0), TEXT, Font::Title, None);
        ui.text("You can change this in Settings > Visual.", Vec2::new(card.x + pad, card.y + ui.px(48.0)), ui.px(13.0), DIM, Font::Text, Some(card));
        let (gap, small) = (ui.px(16.0), ui.px(12.0));
        let tw = ((w - pad * 2.0 - gap * 2.0) / 3.0).round();
        for (i, (_, name, about)) in LAYOUTS.into_iter().enumerate() {
            let t = Rect::new(card.x + pad + (tw + gap) * i as f32, card.y + ui.px(84.0), tw, ui.px(152.0));
            let reach = Rect { h: t.h + ui.px(72.0), ..t };
            if ui.clicked(reach) {
                self.choice = i;
            }
            let dot = |ui: &mut Ui, x: f32, y: f32, r: f32, c: [f32; 4]| ui.fill(Rect::new(t.x + t.w * x - r, t.y + t.h * y - r, r * 2.0, r * 2.0), r, c);
            let bar = |ui: &mut Ui, x: f32, y: f32, w: f32, h: f32, c: [f32; 4]| ui.fill(Rect::new((t.x + t.w * x).round(), (t.y + t.h * y).round(), (t.w * w).round(), (t.h * h).round()), (t.h * h * 0.5).min(ui.px(5.0)), c);
            if i == 0 {
                ui.fill(t, ui.px(10.0), super::super::ORBIT_SKY);
                for k in 0..22 {
                    let (x, y) = ((k as f32 * 0.6180).fract(), (k as f32 * 0.3819 + 0.11).fract());
                    dot(ui, 0.04 + x * 0.92, 0.06 + y * 0.8, ui.px(0.8), super::super::ORBIT_STAR);
                }
                for (k, tint) in super::super::ORBIT_STRANDS.into_iter().enumerate() {
                    let turn = k as f32 * 1.3 + 0.4;
                    let reach = 0.2 + (k % 3) as f32 * 0.07;
                    for s in 1..=16 {
                        let f = s as f32 / 16.0;
                        let a = turn + f * 0.5;
                        dot(ui, 0.5 + a.cos() * reach * f * t.h / t.w, 0.44 + a.sin() * reach * f, ui.px(if s == 16 { 2.2 } else { 1.0 }), veil(tint, 0.25 + 0.75 * f));
                    }
                }
                dot(ui, 0.5, 0.44, ui.px(11.0), super::super::ORBIT_GLOW);
                dot(ui, 0.5, 0.44, ui.px(4.5), super::super::ORBIT_CORE);
                bar(ui, 0.3, 0.86, 0.4, 0.07, veil(super::super::SKETCH, 0.07));
            } else if i == 2 {
                ui.fill(t, ui.px(10.0), super::super::ORBIT_SKY);
                for (g, (x, y, n)) in [(0.3, 0.42, 26), (0.66, 0.34, 16), (0.62, 0.7, 12), (0.22, 0.76, 7)].into_iter().enumerate() {
                    for k in 0..n {
                        let (turn, far) = (k as f32 * 2.4, (k as f32 / 26.0).sqrt() * 0.2);
                        let warm = (k + g) % 9 == 4;
                        let r = if k % 7 == 0 { 2.2 } else { 1.1 };
                        let tint = if warm { super::super::ORBIT_STRANDS[0] } else { super::super::ORBIT_STAR };
                        dot(ui, x + turn.cos() * far * t.h / t.w, y + turn.sin() * far, ui.px(r * 2.0), veil(tint, 0.12));
                        dot(ui, x + turn.cos() * far * t.h / t.w, y + turn.sin() * far, ui.px(r), veil(tint, 0.9));
                    }
                }
                bar(ui, 0.25, 0.08, 0.5, 0.09, veil(super::super::SKETCH, 0.1));
            } else {
                let [r, g, b] = super::super::GROUND;
                ui.fill(t, ui.px(10.0), [r, g, b, 1.0]);
                let [r, g, b] = super::super::RAISED;
                for (k, wide) in [0.16, 0.2, 0.13, 0.18, 0.15, 0.2, 0.12].into_iter().enumerate() {
                    bar(ui, 0.05, 0.1 + k as f32 * 0.085, wide, 0.035, veil(super::super::SKETCH, if k % 3 == 0 { 0.07 } else { 0.16 }));
                }
                bar(ui, 0.31, 0.07, 0.64, 0.6, [r, g, b, 1.0]);
                for (k, wide) in [0.4, 0.52, 0.3, 0.46].into_iter().enumerate() {
                    bar(ui, 0.36, 0.15 + k as f32 * 0.1, wide, 0.035, veil(super::super::SKETCH, 0.14));
                }
                bar(ui, 0.31, 0.72, 0.64, 0.1, [r * 1.6, g * 1.6, b * 1.6, 1.0]);
                bar(ui, 0.3, 0.88, 0.4, 0.06, veil(super::super::SKETCH, 0.07));
            }
            let on = self.choice == i;
            let edge = Rect::new(t.x - ui.px(3.0), t.y - ui.px(3.0), t.w + ui.px(6.0), t.h + ui.px(6.0));
            if on {
                ui.outline(edge, ui.px(13.0), super::super::PICKED);
                let r = Rect::new(t.x + t.w - ui.px(28.0), t.y + ui.px(8.0), ui.px(20.0), ui.px(20.0));
                ui.fill(r, ui.px(10.0), ACTION_FILL);
                let (tick, small) = (inspect::status_icon(crate::agents::Status::Done), ui.px(10.0));
                let iw = ui.measure(tick, small, Font::Icon);
                ui.text_in(tick, Rect { x: (r.x + (r.w - iw) * 0.5).round(), ..r }, small, TEXT, Font::Icon, None);
            } else if ui.hovered(reach) {
                ui.outline(edge, ui.px(13.0), super::super::EDGE_HOVER);
            }
            let y = t.y + t.h + ui.px(12.0);
            ui.text(name, Vec2::new(t.x, y), ui.px(14.0), TEXT, Font::Text, None);
            ui.wrapped(about, Vec2::new(t.x, y + ui.px(S24)), small, DIM, Font::Text, tw, Some(card));
            ui.describe(format!("layout:{}", LAYOUTS[i].0), Role::Button, format!("{name} layout: {about}{}", if on { ", selected" } else { "" }), reach);
        }
        let label = format!("Continue with {}", LAYOUTS[self.choice].1);
        let button = Rect::new(card.x + pad, card.y + card.h - pad - ui.px(ROW), card.w - pad * 2.0, ui.px(ROW));
        done |= leave_card::wide_button(ui, button, "Continue", true);
        ui.describe("layout-continue", Role::Button, format!("{label}, Enter"), button);
        self.config.layout = LAYOUTS[self.choice].0.into();
        if done {
            self.config.first_run = false;
            self.config.save();
        }
    }
}
