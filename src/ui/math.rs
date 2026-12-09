use super::Ui;
use super::diagram::straight;
use super::media::{Job, Look, Raster, SIDE};
use ratex_font::FontId;
use ratex_types::display_item::DisplayItem;
use ratex_types::path_command::PathCommand;
use resvg::tiny_skia::{self, FillRule, Paint, PathBuilder, Pixmap, Transform};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Maths is set a little larger than the text around it, as KaTeX does.
const SIZE: f32 = 1.15;

/// The `$`s of inline maths: no space just inside either one, and no digit right after the closing one, so prices and shell variables stay text.
pub fn inline(inner: &str, after: &str) -> bool {
    !inner.is_empty() && !inner.starts_with(char::is_whitespace) && !inner.ends_with(char::is_whitespace) && !after.starts_with(|c: char| c.is_ascii_digit())
}

struct Pen<'a>(&'a mut PathBuilder, f32, f32, f32);

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.1 + x * self.3, self.2 - y * self.3)
    }
}

impl ttf_parser::OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.0.move_to(p.0, p.1);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.0.line_to(p.0, p.1);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, p) = (self.at(x1, y1), self.at(x, y));
        self.0.quad_to(a.0, a.1, p.0, p.1);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, p) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.0.cubic_to(a.0, a.1, b.0, b.1, p.0, p.1);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

fn paint(c: &ratex_types::color::Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(tiny_skia::Color::from_rgba(c.r, c.g, c.b, c.a).unwrap_or(tiny_skia::Color::WHITE));
    p
}

fn face(id: FontId) -> Option<ttf_parser::Face<'static>> {
    match ratex_katex_fonts::ttf_bytes(&format!("KaTeX_{}.ttf", id.as_str()))? {
        std::borrow::Cow::Borrowed(bytes) => ttf_parser::Face::parse(bytes, 0).ok(),
        std::borrow::Cow::Owned(_) => None,
    }
}

/// TeX drawn white at `em` pixels so the text colour tints it; `meta` is the baseline from the top and the margin.
pub fn render(tex: &str, display: bool, em: f32) -> Option<Raster> {
    use ratex_types::math_style::MathStyle;
    let style = if display { MathStyle::Display } else { MathStyle::Text };
    let options = ratex_layout::LayoutOptions::default().with_style(style).with_color(ratex_types::color::Color::WHITE);
    let laid = ratex_layout::layout(&ratex_parser::parse(tex).ok()?, &options);
    ratex_layout::validate_layout(&laid).ok()?;
    let list = ratex_layout::to_display_list(&laid);
    let pad = (em * 0.1).ceil();
    let (w, h) = ((list.width as f32 * em + pad * 2.0).ceil(), ((list.height + list.depth) as f32 * em + pad * 2.0).ceil());
    if !(1.0..=SIDE as f32).contains(&w) || !(1.0..=SIDE as f32).contains(&h) {
        return None;
    }
    let mut pixmap = Pixmap::new(w as u32, h as u32)?;
    let at = |v: f64| v as f32 * em + pad;
    let mut faces: Vec<(FontId, ttf_parser::Face<'static>)> = Vec::new();
    for item in &list.items {
        match item {
            DisplayItem::GlyphPath { x, y, scale, font, char_code, color } => {
                let id = FontId::parse(font).unwrap_or(FontId::MainRegular);
                if !faces.iter().any(|f| f.0 == id) {
                    faces.push((id, face(id)?));
                }
                let face = &faces.iter().find(|f| f.0 == id)?.1;
                let glyph = face.glyph_index(ratex_font::katex_ttf_glyph_char(id, *char_code))?;
                let mut path = PathBuilder::new();
                face.outline_glyph(glyph, &mut Pen(&mut path, at(*x), at(*y), *scale as f32 * em / face.units_per_em() as f32));
                if let Some(path) = path.finish() {
                    pixmap.fill_path(&path, &paint(color), FillRule::Winding, Transform::identity(), None);
                }
            }
            DisplayItem::Line { x, y, width, thickness, color, .. } => {
                let t = (*thickness as f32 * em).max(1.0);
                if let Some(r) = tiny_skia::Rect::from_xywh(at(*x), at(*y) - t / 2.0, *width as f32 * em, t) {
                    pixmap.fill_rect(r, &paint(color), Transform::identity(), None);
                }
            }
            DisplayItem::Rect { x, y, width, height, color } => {
                if let Some(r) = tiny_skia::Rect::from_xywh(at(*x), at(*y), *width as f32 * em, *height as f32 * em) {
                    pixmap.fill_rect(r, &paint(color), Transform::identity(), None);
                }
            }
            DisplayItem::Path { x, y, commands, fill, color } => {
                let (ox, oy) = (at(*x), at(*y));
                let (px, py) = (|x: f64| ox + x as f32 * em, |y: f64| oy + y as f32 * em);
                // each outline is filled on its own: KaTeX joins stretchy arrows from parts wound in opposite directions
                let mut paths = vec![PathBuilder::new()];
                for c in commands {
                    if matches!(c, PathCommand::MoveTo { .. }) && paths.last().is_some_and(|p| !p.is_empty()) {
                        paths.push(PathBuilder::new());
                    }
                    let path = paths.last_mut()?;
                    match *c {
                        PathCommand::MoveTo { x, y } => path.move_to(px(x), py(y)),
                        PathCommand::LineTo { x, y } => path.line_to(px(x), py(y)),
                        PathCommand::QuadTo { x1, y1, x, y } => path.quad_to(px(x1), py(y1), px(x), py(y)),
                        PathCommand::CubicTo { x1, y1, x2, y2, x, y } => path.cubic_to(px(x1), py(y1), px(x2), py(y2), px(x), py(y)),
                        PathCommand::Close => path.close(),
                    }
                }
                for path in paths.into_iter().filter_map(PathBuilder::finish) {
                    if *fill {
                        pixmap.fill_path(&path, &paint(color), FillRule::EvenOdd, Transform::identity(), None);
                    } else {
                        pixmap.stroke_path(&path, &paint(color), &tiny_skia::Stroke { width: (em * 0.04).max(1.0), ..Default::default() }, Transform::identity(), None);
                    }
                }
            }
        }
    }
    Some(Raster { w: w as u32, h: h as u32, pixels: straight(&pixmap), meta: [list.height as f32 * em + pad, pad] })
}

impl Ui {
    /// `tex` typeset off the UI thread at `size` text pixels, as display maths or inline in a line of text.
    pub fn math(&mut self, tex: &str, display: bool, size: f32) -> Look {
        let em = (size * SIZE).round();
        let mut hasher = DefaultHasher::new();
        ("math", tex, display).hash(&mut hasher);
        let family = hasher.finish();
        em.to_bits().hash(&mut hasher);
        let job = || -> Job {
            let tex = tex.to_string();
            Box::new(move || render(&tex, display, em))
        };
        self.media.look(hasher.finish(), family, self.time, 0.0, false, job)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dollars_hug_the_maths() {
        assert!(inline("x", " and"));
        assert!(!inline(" x", ""));
        assert!(!inline("x ", ""));
        assert!(!inline("5 and ", "10"));
        assert!(!inline("x", "5"));
    }

    #[test]
    fn a_formula_is_drawn_white_around_its_baseline() {
        let r = render(r"\frac{a}{b} + \sqrt{x^2}", false, 20.0).expect("typeset");
        let [base, pad] = r.meta;
        assert!(pad >= 2.0 && base > pad && base < r.h as f32 - pad, "{:?}", r.meta);
        assert!(r.pixels.chunks(4).any(|p| p[3] > 200 && p[0] > 200), "white ink");
        assert!(r.pixels.chunks(4).filter(|p| p[3] > 0).count() < (r.w * r.h) as usize / 2, "on a clear background");
        let display = render(r"\sum_{k=0}^{n} k", true, 20.0).expect("typeset");
        assert!(display.h > r.h / 2);
        assert!(render(r"\frac{a", false, 20.0).is_none(), "a broken formula is not drawn");
    }
}
