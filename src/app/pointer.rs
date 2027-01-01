use crate::*;

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const HOVER_LINGER: f32 = 0.12;
const PICK_RADIUS: f32 = 9.0;
const DRAG_STRIP: f32 = 32.0;
const RESIZE_EDGE: f32 = 6.0;
const LENS_FOLLOW: f32 = 6.0;
const LENS_FADE: f32 = 2.0;

fn resize_cursor(d: ResizeDirection) -> CursorIcon {
    use ResizeDirection::*;
    match d {
        East | West => CursorIcon::EwResize,
        North | South => CursorIcon::NsResize,
        NorthWest | SouthEast => CursorIcon::NwseResize,
        NorthEast | SouthWest => CursorIcon::NeswResize,
    }
}

impl State {
    pub(crate) fn over_ui(&self) -> bool {
        self.cursor.is_some_and(|p| self.ui.over_ui(p))
    }

    pub(crate) fn cursor_ray(&self) -> Option<(Vec3, Vec3)> {
        let c = Some(self.lens).filter(|_| self.lens_on > 0.5)?;
        let size = self.renderer.size();
        let inv = self.scene.camera.view_proj(size.x / size.y).inverse();
        let ndc = Vec2::new(c.x / size.x * 2.0 - 1.0, 1.0 - c.y / size.y * 2.0);
        let unproject = |z: f32| {
            let p = inv * ndc.extend(z).extend(1.0);
            p.xyz() / p.w
        };
        Some((self.scene.camera.eye(), (unproject(1.0) - unproject(0.0)).normalize()))
    }

    /// The nucleus on screen: its centre and the radius that takes a click.
    pub(crate) fn nucleus(&self) -> (Vec2, f32) {
        let cam = &self.scene.camera;
        let project = |w: Vec3| cam.project(w, self.renderer.size()).map_or(Vec2::ZERO, |p| p.0);
        let centre = project(Vec3::ZERO);
        let radius = (project(cam.view().row(0).truncate() * 0.9) - centre).length();
        (centre, radius.max(24.0 * self.window.scale_factor() as f32))
    }

    pub(crate) fn over_nucleus(&self, p: Vec2) -> bool {
        if self.shell.in_vault() {
            return false;
        }
        let (centre, radius) = self.nucleus();
        (p - centre).length() <= radius
    }

    fn strand_at(&self, p: Vec2) -> Option<String> {
        if self.shell.in_vault() {
            return None;
        }
        let radius = PICK_RADIUS * self.window.scale_factor() as f32;
        let id = &self.scene.strands[self.scene.pick(p, self.renderer.size(), radius)?].id;
        self.store.get(id).map(|a| a.id.clone())
    }

    pub(crate) fn update_hover(&mut self, dt: f32) {
        if self.dragging || self.shell.blocks_hover() {
            self.hover = None;
            return;
        }
        let on_card = matches!((self.cursor, self.shell.card), (Some(p), Some(card)) if card.contains(p));
        let picked = self.cursor.filter(|_| !self.over_ui()).and_then(|p| Some((self.strand_at(p)?, p)));
        match picked {
            Some((id, p)) => {
                if self.hover.as_ref().is_none_or(|h| h.0 != id) {
                    self.hover = Some((id, p + Vec2::splat(14.0 * self.window.scale_factor() as f32)));
                }
                self.hover_out = 0.0;
            }
            None if on_card => self.hover_out = 0.0,
            None if self.selected.is_some() && !self.shell.wants_keys() => {
                let id = self.selected.clone().unwrap_or_default();
                let tip = self.scene.strands.iter().find(|s| s.id == id).and_then(|s| self.scene.camera.project(s.pts[POINTS - 1], self.renderer.size()));
                match tip {
                    Some((p, _)) => self.hover = Some((id, p + Vec2::splat(14.0 * self.window.scale_factor() as f32))),
                    None => self.selected = None,
                }
                self.hover_out = 0.0;
            }
            None => {
                self.hover_out += dt;
                if self.hover_out > HOVER_LINGER {
                    self.hover = None;
                }
            }
        }
    }

    pub(crate) fn fly(&mut self) {
        let (on, still) = (self.shell.in_vault(), self.scene.reduced);
        let (cam, sky) = (&mut self.scene.camera, &mut self.shell.sky);
        if std::mem::replace(&mut self.vaulted, on) != on {
            if let Some(s) = self.stand.replace(cam.stand()) {
                cam.take(s, still);
            }
            (self.selected, self.hover) = (None, None);
        }
        if on {
            (cam.range, cam.reach) = (sky.range, sky.reach);
            if let Some(balls) = sky.fly.take() {
                let (at, dist) = sky.framed(&balls, cam.view(), self.renderer.size());
                cam.look(at, dist, still);
            }
        }
    }

    pub(crate) fn bend(&mut self, dt: f32) {
        let at = self.cursor.filter(|_| !self.over_ui() && !self.scene.reduced && !self.shell.in_vault());
        if let Some(p) = at {
            if self.lens_on < 0.01 {
                self.lens = p;
            }
            ui::ease(&mut self.lens.x, p.x, LENS_FOLLOW, dt);
            ui::ease(&mut self.lens.y, p.y, LENS_FOLLOW, dt);
        }
        ui::ease(&mut self.lens_on, at.is_some() as u8 as f32, if at.is_some() { LENS_FOLLOW } else { LENS_FADE }, dt);
    }

    pub(crate) fn cycle(&mut self, back: bool) {
        self.scene.sleep(false, &self.store);
        let size = self.renderer.size();
        let ids: Vec<&String> = self.scene.strands.iter().filter(|s| self.shell.in_vault() || self.scene.tip_on_screen(s, size)).map(|s| &s.id).filter(|id| self.store.get(id).is_some()).collect();
        if ids.is_empty() {
            return;
        }
        let at = self.selected.as_ref().and_then(|sel| ids.iter().position(|id| *id == sel));
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => ids.len() - 1,
            (Some(i), false) => (i + 1) % ids.len(),
            (Some(i), true) => (i + ids.len() - 1) % ids.len(),
        };
        let next = ids[next].clone();
        (self.selected, self.hover) = (Some(next.clone()), None);
        if self.shell.in_vault() {
            self.open_strand(next);
        }
    }

    pub(crate) fn open_strand(&mut self, id: String) {
        let _step = stall::step("opening a chat");
        self.store.touch(&id);
        self.scene.sync(&self.store);
        self.shell.open_aimed(&mut self.ui, id);
    }

    pub(crate) fn edge_at(&self, p: Vec2) -> Option<ResizeDirection> {
        if self.window.is_maximized() {
            return None;
        }
        use ResizeDirection::*;
        let (m, s) = (RESIZE_EDGE * self.window.scale_factor() as f32, self.renderer.size());
        let (l, r, t, b) = (p.x < m, p.x >= s.x - m, p.y < m, p.y >= s.y - m);
        Some(match (l, r, t, b) {
            (true, _, true, _) => NorthWest,
            (_, true, true, _) => NorthEast,
            (true, _, _, true) => SouthWest,
            (_, true, _, true) => SouthEast,
            (true, ..) => West,
            (_, true, ..) => East,
            (_, _, true, _) => North,
            (_, _, _, true) => South,
            _ => return None,
        })
    }

    pub(crate) fn dropped(&mut self, path: &std::path::Path) {
        if std::mem::take(&mut self.dropping) {
            self.shell.drag_end(true);
        }
        self.window.focus_window();
        self.key(Key::Text(self.shell.drop_text(&self.ui, path)));
    }

    pub(crate) fn pointer(&mut self, p: Option<Vec2>) {
        if let (true, Some(last), Some(p)) = (self.dragging, self.cursor, p) {
            let d = p - last;
            self.scene.camera.orbit(d.x, d.y);
        }
        (self.cursor, self.ui.input.cursor, self.ui.input.moved) = (p, p, true);
        self.selected = None;
        self.dragging &= p.is_some();
        let edge = p.filter(|_| !self.dragging && !self.scripted).and_then(|p| self.edge_at(p));
        self.edge = edge;
        self.show_cursor();
    }

    pub(crate) fn show_cursor(&mut self) {
        let pull = self.shell.resize;
        let card = match (pull.x != 0.0, pull.y != 0.0) {
            (false, false) => CursorIcon::Default,
            (true, false) => CursorIcon::EwResize,
            (false, true) => CursorIcon::NsResize,
            _ if pull.x == pull.y => CursorIcon::NwseResize,
            _ => CursorIcon::NeswResize,
        };
        let icon = self.edge.map_or(card, resize_cursor);
        if icon != self.icon {
            self.icon = icon;
            self.window.set_cursor(icon);
        }
    }

    pub(crate) fn button(&mut self, pressed: bool) {
        let free = !self.over_ui();
        let now = Instant::now();
        let strip = if self.shell.console() { DRAG_STRIP * self.ui.scale } else { DRAG_STRIP * self.window.scale_factor() as f32 };
        let caption = free && !self.scripted && self.cursor.is_some_and(|p| p.y < strip && !self.over_nucleus(p) && self.strand_at(p).is_none() && self.shell.label_at(p).is_none() && self.shell.sky_star(&self.ui, p).is_none());
        if pressed && !std::mem::take(&mut self.ring_press) {
            (self.ui.ring, self.ui.ring_held) = (None, None);
        }
        let i = &mut self.ui.input;
        if pressed {
            let double = now - self.last_press < DOUBLE_CLICK;
            if let Some(edge) = self.edge {
                let _ = self.window.drag_resize_window(edge);
                return;
            }
            if caption {
                if double {
                    self.window.set_maximized(!self.window.is_maximized());
                } else {
                    let _ = self.window.drag_window();
                }
                self.last_press = now;
                return;
            }
            (i.down, i.pressed, i.double) = (true, true, double);
            self.last_press = now;
            self.dragging = free;
            self.press_at = self.cursor.filter(|p| free && (!self.shell.holds_clicks() || self.shell.sky_star(&self.ui, *p).is_some()));
            return;
        }
        (i.down, self.dragging) = (false, false);
        if let (Some(a), Some(p)) = (self.press_at.take(), self.cursor) {
            if a.distance(p) >= 5.0 {
            } else if let Some(i) = self.shell.sky_star(&self.ui, p) {
                self.shell.sky_open(&mut self.ui, i);
            } else if self.over_nucleus(p) {
                self.shell.open_prompt(&mut self.ui, "");
            } else if let Some(id) = self.strand_at(p).or_else(|| self.shell.label_at(p)) {
                self.selected = None;
                self.open_strand(id);
            }
        }
    }

    pub(crate) fn wheel(&mut self, steps: f32) {
        if self.over_ui() || self.shell.peeking().is_some() {
            self.ui.input.scroll += steps;
        } else if let Some(p) = self.cursor.filter(|_| self.shell.in_vault()) {
            let cam = &mut self.scene.camera;
            let at = self.shell.sky.hovered().unwrap_or(cam.under(p, self.renderer.size(), None));
            cam.zoom_at(steps, at);
        } else {
            self.scene.camera.zoom(steps);
        }
    }
}
