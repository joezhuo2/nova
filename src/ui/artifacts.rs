use super::{AMBER, DIM, Font, HOVER, LINE, Rect, TEXT, Ui, ROUND, S12, S24, S8};
use crate::agents::Agent;
use crate::artifacts::{Card, ONLINE};
use accesskit::Role;
use std::path::PathBuf;
use std::sync::mpsc::{TryRecvError, channel};

const LOG: &str = "\u{E8A5}";
const CHART: &str = "\u{E9D2}";
const PICTURE: &str = "\u{E91B}";
const CODE: &str = "\u{E943}";
const VIEW: &str = "\u{E890}";
const OPEN: &str = "\u{E8A7}";
const EXPLORE: &str = "\u{E838}";
const GLOBE: &str = "\u{E774}";

const FEW: usize = 16;
const FRESH: f32 = 2.0;

pub(super) type Stat = Option<(u64, u64)>;

impl Ui {
    fn restat(&mut self, paths: Vec<PathBuf>) {
        let look = |paths: Vec<PathBuf>| {
            let one = |p: PathBuf| {
                let s = crate::artifacts::stat(&p);
                (p, s)
            };
            paths.into_iter().map(one).collect::<Vec<_>>()
        };
        if let Some(rx) = &self.stating {
            match rx.try_recv() {
                Ok(all) => self.stats.extend(all.into_iter().map(|(p, s)| (p, (s, self.time)))),
                Err(TryRecvError::Empty) => return self.unsettled = true,
                Err(TryRecvError::Disconnected) => {}
            }
            self.stating = None;
        } else if paths.len() > FEW {
            let (tx, rx) = channel();
            std::thread::spawn(move || tx.send(look(paths)));
            (self.stating, self.unsettled) = (Some(rx), true);
        } else {
            self.stats.extend(look(paths).into_iter().map(|(p, s)| (p, (s, self.time))));
        }
    }

    pub(super) fn cards_known(&mut self, agents: &[&Agent]) -> bool {
        let (mut new, mut old) = (Vec::new(), Vec::new());
        for a in agents {
            crate::artifacts::cards(a, |p| {
                match self.stats.get(p) {
                    None => new.push(p.to_path_buf()),
                    Some(s) if self.time - s.1 >= FRESH => old.push(p.to_path_buf()),
                    Some(_) => {}
                }
                None
            });
        }
        let known = new.len() <= FEW;
        new.append(&mut old);
        if !new.is_empty() {
            self.restat(new);
        }
        known
    }

    pub(super) fn cards(&mut self, a: &Agent) -> Vec<Card> {
        let (now, mut old) = (self.time, Vec::new());
        let cards = |stats: &mut std::collections::HashMap<PathBuf, (Stat, f32)>, old: &mut Vec<PathBuf>| {
            crate::artifacts::cards(a, |p| {
                let s = *stats.entry(p.to_path_buf()).or_insert_with(|| (crate::artifacts::stat(p), now));
                if now - s.1 >= FRESH {
                    old.push(p.to_path_buf());
                }
                s.0
            })
        };
        let all = cards(&mut self.stats, &mut old);
        if old.is_empty() {
            return all;
        }
        self.restat(old);
        cards(&mut self.stats, &mut Vec::new())
    }
}

pub(super) fn height(ui: &Ui) -> f32 {
    ui.px(48.0)
}

fn glyph(kind: &str) -> &'static str {
    match kind {
        "xlsx" => CHART,
        "pptx" => PICTURE,
        "html" | "htm" => CODE,
        ONLINE => GLOBE,
        _ => LOG,
    }
}

pub(super) fn press(c: &Card) -> Option<(usize, &'static str)> {
    match c.size {
        _ if c.kind == ONLINE => Some((3, "Opens in your browser, where you are signed in to claude.ai")),
        Some(s) if crate::artifacts::shows(&c.path, s) => Some((0, "Opens in Nova, in the chat's preview")),
        Some(_) if cfg!(windows) => Some((1, "Opens in its own app: it is too big to show in Nova")),
        Some(_) => Some((1, "Opens in its own app: Nova's preview needs Windows")),
        None => None,
    }
}

pub(super) fn about(c: &Card) -> (String, [u8; 4]) {
    match c.size {
        Some(s) => (format!("{} · {}", c.kind.to_uppercase(), crate::artifacts::size(s)), DIM),
        None if c.kind == ONLINE => ("Page on claude.ai".into(), DIM),
        None => ("Missing: the file is no longer there".into(), AMBER),
    }
}

pub(super) fn run(ui: &mut Ui, c: &Card, what: usize) {
    match what {
        0 => ui.preview = Some((c.path.clone(), 0)),
        1 => _ = crate::platform::open(&c.path),
        3 => crate::platform::browse(&c.path.to_string_lossy()),
        _ => _ = crate::platform::reveal(&c.path),
    }
}

pub(super) fn card(ui: &mut Ui, c: &Card, r: Rect, clip: Rect, key: &str) {
    let (size, small, pad) = (ui.px(13.0), ui.px(11.5), ui.px(S12));
    let shown = r.intersect(&clip);
    if shown.h < 1.0 {
        return;
    }
    let online = c.kind == ONLINE;
    let inside = c.size.is_some_and(|s| crate::artifacts::shows(&c.path, s));
    let press = press(c);
    ui.fill(shown, ui.px(ROUND), HOVER);
    if press.is_some() && ui.hovered(shown) {
        ui.fill(shown, ui.px(ROUND), HOVER);
    }
    let icon = Rect::new(r.x + pad, r.y, ui.px(22.0), r.h);
    let w = ui.measure(glyph(c.kind), ui.px(18.0), Font::Icon);
    let line = (size * LINE).round();
    ui.text_in(glyph(c.kind), Rect { x: (icon.x + (icon.w - w) * 0.5).round(), y: r.y + ((r.h - line) * 0.5).round(), h: line, ..icon }, ui.px(18.0), if online || c.size.is_some() { TEXT } else { DIM }, Font::Icon, Some(shown));
    let all = [(VIEW, format!("Preview {} in the chat", c.name), 0), (OPEN, format!("Open {} in its app", c.name), 1), (EXPLORE, format!("Show {} in its folder", c.name), 2)];
    let web = [(OPEN, format!("Open {} in your browser", c.name), 3)];
    let buttons = match (c.size.is_some(), inside) {
        _ if online => &web[..],
        (false, _) => &all[..0],
        (true, true) => &all[..],
        (true, false) => &all[1..],
    };
    let b = ui.px(28.0);
    let right = r.x + r.w - pad - buttons.len() as f32 * (b + ui.px(2.0));
    let text_x = icon.x + icon.w + ui.px(S12);
    let text_w = (right - text_x - ui.px(S8)).max(0.0);
    let top = r.y + ((r.h - line - (small * LINE).round()) * 0.5).round();
    let name = ui.fit(&c.name, size, Font::Text, text_w);
    ui.text_in(&name, Rect::new(text_x, top, text_w, line), size, TEXT, Font::Text, Some(shown));
    let (about, tone) = about(c);
    ui.text_in(&about, Rect::new(text_x, top + line, text_w, (small * LINE).round()), small, tone, Font::Text, Some(shown));
    match press {
        Some((_, tip)) => {
            ui.hint(shown, &format!("{}\n{tip}", c.name));
            ui.describe(format!("{key}:card"), Role::Button, format!("{}, {about}. {tip}", c.name), shown);
        }
        None => ui.describe(format!("{key}:card"), Role::Group, format!("{}, {about}", c.name), shown),
    }
    let mut hit = press.filter(|_| ui.clicked(shown)).map(|p| p.0);
    for (i, (glyph, tip, what)) in buttons.iter().enumerate().filter(|_| r.within(&clip)) {
        let at = Rect::new(right + i as f32 * (b + ui.px(2.0)), r.y + ((r.h - b) * 0.5).round(), b, b);
        if super::preview_tab::icon(ui, at, glyph, tip, &format!("{key}:{what}"), true) {
            hit = Some(*what);
        }
    }
    if let Some(what) = hit {
        run(ui, c, what);
    }
}

pub(super) fn choice(ui: &mut Ui, r: Rect, rendered: bool, key: &str) -> Option<bool> {
    let size = ui.px(12.5);
    let mut x = r.x;
    let mut picked = None;
    for (label, is) in [("Source", false), ("Rendered", true)] {
        let w = ui.measure(label, size, Font::Text) + ui.px(S24);
        let at = Rect::new(x, r.y, w, r.h);
        x += w + ui.px(4.0);
        if is == rendered {
            ui.fill(at, ui.px(ROUND), HOVER);
        }
        let line = (size * LINE).round();
        ui.text_in(label, Rect::new(at.x + ui.px(S12), at.y + ((at.h - line) * 0.5).round(), w, line), size, if is == rendered { TEXT } else { DIM }, Font::Text, None);
        let node = ui.access.len();
        ui.describe(format!("{key}:{label}"), Role::Tab, label, at);
        ui.access[node].value = (is == rendered).then(|| "selected".into());
        if is != rendered && ui.button(at) {
            picked = Some(is);
        }
    }
    picked
}
