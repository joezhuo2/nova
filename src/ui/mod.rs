pub mod bar;
pub mod input;
pub mod inspect;
pub mod render;

use glam::Vec2;
use glyphon::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, TextArea, TextBounds};
use input::TextInput;
use std::collections::HashMap;
use winit::keyboard::{ModifiersState, NamedKey};

pub const TEXT: [u8; 4] = [236, 238, 244, 255];
pub const DIM: [u8; 4] = [236, 238, 244, 135];
pub const AMBER: [u8; 4] = [255, 184, 77, 255];
pub const RED: [u8; 4] = [255, 110, 98, 255];
const GLASS: [f32; 4] = [0.03, 0.034, 0.045, 0.34];
const CARD: [f32; 4] = [0.05, 0.05, 0.056, 0.62];
const BORDER: [f32; 4] = [1.0, 1.0, 1.0, 0.11];
const HOVER: [f32; 4] = [1.0, 1.0, 1.0, 0.045];
pub const LINE: f32 = 1.3;
const MENU_ROWS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Text,
    Title,
    Icon,
}

pub fn attrs(font: Font) -> Attrs<'static> {
    Attrs::new().family(Family::Name(match font {
        // shortcut: Noto fonts installed with Windows stand in for Open Sans and Lora, bundle those to match exactly
        Font::Text => "Noto Sans",
        Font::Title => "Noto Serif",
        // shortcut: Windows 11 system icon font, bundle Phosphor when other platforms are built
        Font::Icon => "Segoe Fluent Icons",
    }))
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }

    pub fn intersect(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = ((self.x + self.w).min(o.x + o.w), (self.y + self.h).min(o.y + o.h));
        Rect::new(x, y, (r - x).max(0.0), (b - y).max(0.0))
    }

    pub fn overlaps(&self, o: &Rect) -> bool {
        let i = self.intersect(o);
        i.w > 0.0 && i.h > 0.0
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Key {
    Named(NamedKey),
    Shortcut(String),
    Text(String),
}

#[derive(Default)]
pub struct Input {
    pub cursor: Option<Vec2>,
    pub down: bool,
    pub pressed: bool,
    pub double: bool,
    pub moved: bool,
    pub scroll: f32,
    pub keys: Vec<Key>,
    pub mods: ModifiersState,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Quad {
    rect: [f32; 4],
    color: [f32; 4],
    border: [f32; 4],
    params: [f32; 4],
}

type TextKey = (String, u32, Font, u32);

struct Cached {
    buffer: Buffer,
    size: Vec2,
    used: bool,
}

enum Src {
    Label(TextKey),
    Input(usize),
}

struct TextItem {
    src: Src,
    pos: Vec2,
    clip: Rect,
    color: [u8; 4],
}

#[derive(Default)]
pub struct Scroll {
    pos: f32,
    target: f32,
}

#[derive(Default)]
pub struct Menu {
    pub sel: usize,
    pub closing: bool,
    t: f32,
    scroll: f32,
    target: f32,
}

pub struct Ui {
    pub input: Input,
    pub size: Vec2,
    pub scale: f32,
    pub dt: f32,
    pub inputs: Vec<TextInput>,
    fonts: FontSystem,
    swash: SwashCache,
    cache: HashMap<TextKey, Cached>,
    quads: Vec<Quad>,
    texts: Vec<TextItem>,
    hits: Vec<Rect>,
}

impl Menu {
    pub fn done(&self) -> bool {
        self.closing && self.t < 0.02
    }
}

pub fn ease(value: &mut f32, target: f32, rate: f32, dt: f32) {
    *value += (target - *value) * (1.0 - (-rate * dt).exp());
}

impl Ui {
    pub fn new() -> Self {
        Ui {
            input: Input::default(),
            size: Vec2::ONE,
            scale: 1.0,
            dt: 0.0,
            inputs: Vec::new(),
            fonts: FontSystem::new(),
            swash: SwashCache::new(),
            cache: HashMap::new(),
            quads: Vec::new(),
            texts: Vec::new(),
            hits: Vec::new(),
        }
    }

    pub fn begin(&mut self, size: Vec2, scale: f32, dt: f32) {
        (self.size, self.scale, self.dt) = (size, scale, dt);
        self.quads.clear();
        self.texts.clear();
        self.hits.clear();
    }

    pub fn end(&mut self) {
        self.cache.retain(|_, c| std::mem::take(&mut c.used));
        let i = &mut self.input;
        (i.pressed, i.double, i.moved, i.scroll) = (false, false, false, 0.0);
        i.keys.clear();
    }

    pub fn px(&self, logical: f32) -> f32 {
        (logical * self.scale).round()
    }

    pub fn over_ui(&self, p: Vec2) -> bool {
        self.hits.iter().any(|r| r.contains(p))
    }

    pub fn hovered(&self, rect: Rect) -> bool {
        self.input.cursor.is_some_and(|p| rect.contains(p))
    }

    pub fn clicked(&self, rect: Rect) -> bool {
        self.input.pressed && self.hovered(rect)
    }

    pub fn key(&mut self, named: NamedKey) -> bool {
        let found = self.input.keys.iter().position(|k| *k == Key::Named(named));
        found.map(|i| self.input.keys.remove(i)).is_some()
    }

    pub fn new_input(&mut self) -> usize {
        self.inputs.push(TextInput::new(&mut self.fonts));
        self.inputs.len() - 1
    }

    pub fn set_input(&mut self, input: usize, text: &str) {
        self.inputs[input].set_text(&mut self.fonts, text);
    }

    // shortcut: every lookup copies and hashes the text, cache by id if long histories show up in a profile
    fn cached(&mut self, text: &str, size: f32, font: Font, wrap: f32) -> (TextKey, Vec2) {
        let key = (text.to_string(), (size * 16.0) as u32, font, wrap as u32);
        let fonts = &mut self.fonts;
        let c = self.cache.entry(key.clone()).or_insert_with(|| {
            let line = (size * LINE).round();
            let mut buffer = Buffer::new(fonts, Metrics::new(size, line));
            buffer.set_size((wrap > 0.0).then_some(wrap), None);
            buffer.set_text(text, &attrs(font), Shaping::Advanced, None);
            buffer.shape_until_scroll(fonts, false);
            let (width, lines) = buffer.layout_runs().fold((0.0, 0), |(w, n), r| (f32::max(w, r.line_w), n + 1));
            Cached { buffer, size: Vec2::new(width, lines.max(1) as f32 * line), used: true }
        });
        c.used = true;
        (key, c.size)
    }

    pub fn measure(&mut self, text: &str, size: f32, font: Font) -> f32 {
        self.cached(text, size, font, 0.0).1.x
    }

    pub fn wrapped_height(&mut self, text: &str, size: f32, width: f32) -> f32 {
        self.cached(text, size, Font::Text, width).1.y
    }

    pub fn text(&mut self, text: &str, pos: Vec2, size: f32, color: [u8; 4], font: Font, clip: Option<Rect>) -> f32 {
        self.wrapped(text, pos, size, color, font, 0.0, clip).x
    }

    pub fn wrapped(&mut self, text: &str, pos: Vec2, size: f32, color: [u8; 4], font: Font, wrap: f32, clip: Option<Rect>) -> Vec2 {
        let (key, extent) = self.cached(text, size, font, wrap);
        let clip = clip.unwrap_or(Rect::new(0.0, 0.0, self.size.x, self.size.y));
        self.texts.push(TextItem { src: Src::Label(key), pos, clip, color });
        extent
    }

    /// Top of a list of `content` height inside `view`: wheel input eased, newest rows kept at the bottom.
    pub fn scroll(&mut self, s: &mut Scroll, view: Rect, content: f32) -> f32 {
        let wheel = if self.hovered(view) { std::mem::take(&mut self.input.scroll) } else { 0.0 };
        let over = (content - view.h).max(0.0);
        s.target = (s.target + wheel * self.px(60.0)).clamp(0.0, over);
        ease(&mut s.pos, s.target, 18.0, self.dt);
        if over == 0.0 { view.y } else { view.y + view.h - content + s.pos.min(over) }
    }

    pub fn text_in(&mut self, text: &str, row: Rect, size: f32, color: [u8; 4], font: Font, clip: Option<Rect>) -> f32 {
        let y = row.y + (row.h - (size * LINE).round()) * 0.5;
        self.text(text, Vec2::new(row.x, y), size, color, font, clip)
    }

    pub fn fill(&mut self, rect: Rect, radius: f32, color: [f32; 4]) {
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color, border: [0.0; 4], params: [radius, 0.0, 0.0, 1.0] });
    }

    pub fn panel(&mut self, rect: Rect, radius: f32, opacity: f32) {
        let params = [radius, self.px(1.0), 1.0, opacity];
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color: GLASS, border: BORDER, params });
        self.hits.push(rect);
    }

    pub fn card(&mut self, rect: Rect, radius: f32, opacity: f32) {
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color: CARD, border: [0.0; 4], params: [radius, 0.0, 1.0, opacity] });
        self.hits.push(rect);
    }

    pub fn button(&mut self, rect: Rect) -> bool {
        if self.hovered(rect) {
            self.fill(rect, self.px(7.0), HOVER);
        }
        self.clicked(rect)
    }

    /// A closing menu shrinks back to its anchor and takes no input; drop it once `Menu::done`.
    pub fn menu(&mut self, m: &mut Menu, anchor: Rect, above: bool, width: f32, items: &[String]) -> Option<usize> {
        let (row, pad, size) = (self.px(30.0), self.px(6.0), self.px(13.0));
        let shown = items.len().min(MENU_ROWS);
        let full = shown as f32 * row + pad * 2.0;
        let live = !m.closing;
        ease(&mut m.t, if live { 1.0 } else { 0.0 }, 20.0, self.dt);
        let h = (full * m.t).round();
        let x = anchor.x.min(self.size.x - width - pad).max(pad);
        let top = if above { anchor.y - self.px(8.0) - full } else { anchor.y + anchor.h + self.px(8.0) };
        let panel = Rect::new(x, if above { top + full - h } else { top }, width, h);
        let list = Rect::new(x, top + pad, width, full - pad * 2.0).intersect(&panel);
        if h < 2.0 {
            return None;
        }
        self.panel(panel, self.px(12.0), m.t.min(1.0));

        let last = items.len().saturating_sub(1);
        let before = m.sel.min(last);
        m.sel = before;
        if live && self.key(NamedKey::ArrowDown) {
            m.sel = (m.sel + 1).min(last);
        }
        if live && self.key(NamedKey::ArrowUp) {
            m.sel = m.sel.saturating_sub(1);
        }
        if m.sel != before || (live && m.t < 0.5) {
            m.target = m.target.clamp((m.sel + 1 - shown.min(m.sel + 1)) as f32 * row, m.sel as f32 * row);
        }
        let wheel = if live && self.hovered(panel) { std::mem::take(&mut self.input.scroll) } else { 0.0 };
        m.target = (m.target - wheel * row * 2.0).clamp(0.0, (items.len() - shown) as f32 * row);
        ease(&mut m.scroll, m.target, 18.0, self.dt);

        let mut picked = (live && !items.is_empty() && self.key(NamedKey::Enter)).then_some(m.sel);
        let alpha = |c: [u8; 4]| [c[0], c[1], c[2], (c[3] as f32 * m.t.min(1.0)) as u8];
        for (i, item) in items.iter().enumerate() {
            let r = Rect::new(x + pad, top + pad + i as f32 * row - m.scroll, width - pad * 2.0, row);
            let visible = r.intersect(&list);
            if visible.h <= 0.0 {
                continue;
            }
            if live && self.hovered(visible) {
                if self.input.moved || wheel != 0.0 {
                    m.sel = i;
                }
                if self.input.pressed {
                    picked = Some(i);
                }
            }
            if i == m.sel {
                self.fill(visible, self.px(7.0), HOVER);
            }
            let label = Rect { x: r.x + self.px(10.0), ..r };
            self.text_in(item, label, size, alpha(if i == m.sel { TEXT } else { DIM }), Font::Text, Some(visible));
        }
        picked
    }

    pub fn text_areas(&mut self) -> (&mut FontSystem, &mut SwashCache, Vec<TextArea<'_>>) {
        let Ui { fonts, swash, texts, cache, inputs, .. } = self;
        let areas = texts
            .iter()
            .filter_map(|t| {
                let buffer = match &t.src {
                    Src::Label(key) => &cache.get(key)?.buffer,
                    Src::Input(i) => inputs[*i].buffer(),
                };
                let c = t.clip;
                Some(TextArea {
                    buffer,
                    left: t.pos.x,
                    top: t.pos.y,
                    scale: 1.0,
                    bounds: TextBounds { left: c.x as i32, top: c.y as i32, right: (c.x + c.w) as i32, bottom: (c.y + c.h) as i32 },
                    default_color: Color::rgba(t.color[0], t.color[1], t.color[2], t.color[3]),
                    custom_glyphs: &[],
                })
            })
            .collect();
        (fonts, swash, areas)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_reaches_target_without_overshoot() {
        let mut v = 0.0;
        for _ in 0..240 {
            ease(&mut v, 1.0, 20.0, 1.0 / 60.0);
            assert!(v <= 1.0);
        }
        assert!(v > 0.999);
    }

    #[test]
    fn menu_grows_open_and_shrinks_closed_without_taking_input() {
        let mut ui = Ui::new();
        let mut m = Menu::default();
        let items = ["one".to_string(), "two".to_string()];
        let anchor = Rect::new(100.0, 300.0, 80.0, 30.0);
        let frame = |ui: &mut Ui, m: &mut Menu, keys: Vec<Key>| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.input.keys = keys;
            let picked = ui.menu(m, anchor, true, 120.0, &items);
            (picked, ui.hits.last().map_or(0.0, |r| r.h))
        };
        let (_, first) = frame(&mut ui, &mut m, Vec::new());
        let open = (0..60).map(|_| frame(&mut ui, &mut m, Vec::new()).1).last().unwrap();
        assert!(first < open && open == 72.0, "{first} then {open}");
        assert_eq!(frame(&mut ui, &mut m, vec![Key::Named(NamedKey::Enter)]).0, Some(0));
        m.closing = true;
        assert_eq!(frame(&mut ui, &mut m, vec![Key::Named(NamedKey::Enter)]).0, None);
        assert!(!m.done());
        (0..60).for_each(|_| _ = frame(&mut ui, &mut m, Vec::new()));
        assert!(m.done());
    }

    #[test]
    fn rect_intersection_clips_and_empties() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(a.intersect(&Rect::new(5.0, 5.0, 10.0, 10.0)), Rect::new(5.0, 5.0, 5.0, 5.0));
        assert_eq!(a.intersect(&Rect::new(20.0, 0.0, 5.0, 5.0)).w, 0.0);
        assert!(a.contains(Vec2::new(9.9, 0.0)) && !a.contains(Vec2::new(10.0, 0.0)));
        assert!(a.overlaps(&Rect::new(9.0, 9.0, 5.0, 5.0)) && !a.overlaps(&Rect::new(10.0, 0.0, 5.0, 5.0)));
    }

    #[test]
    fn scroll_keeps_the_newest_rows_in_view_and_eases_back() {
        let mut ui = Ui::new();
        let view = Rect::new(0.0, 100.0, 200.0, 50.0);
        let mut s = Scroll::default();
        ui.begin(Vec2::new(400.0, 400.0), 1.0, 0.016);
        assert_eq!(ui.scroll(&mut s, view, 30.0), 100.0);
        assert_eq!(ui.scroll(&mut s, view, 120.0), 100.0 + 50.0 - 120.0);
        (ui.input.cursor, ui.input.scroll) = (Some(Vec2::new(10.0, 110.0)), 10.0);
        for _ in 0..200 {
            ui.scroll(&mut s, view, 120.0);
        }
        assert!((ui.scroll(&mut s, view, 120.0) - 100.0).abs() < 0.5, "wheel up stops at the first row");
    }

    #[test]
    fn wrapped_text_is_taller_than_one_line() {
        let mut ui = Ui::new();
        let one = ui.wrapped_height("short", 14.0, 400.0);
        let many = ui.wrapped_height(&"several words that will not fit ".repeat(8), 14.0, 120.0);
        assert!(many >= one * 3.0, "{one} vs {many}");
    }

}
