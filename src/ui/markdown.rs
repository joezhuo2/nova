use super::{CODE, Cached, DIM, Font, LINE, Rect, TEXT, TextKey, Ui, attrs, extent, input};
use glam::Vec2;
use glyphon::{Attrs, Buffer, Metrics, Shaping, Weight};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::borrow::Cow;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

const COPY: &str = "\u{E8C8}";
const COPIED: &str = "\u{E73E}";
const COPIED_SECONDS: f32 = 1.5;
const RULE: &str = "────────────────";
const GAP: u8 = 4;
const PROSE: f32 = 1.5;
const SCALES: [f32; 5] = [1.0, 1.08, 1.2, 1.38, 0.45];
const SUPER: (&str, &str) = ("0123456789+-=()nixyabcdefghjklmoprstuvwzT", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿⁱˣʸᵃᵇᶜᵈᵉᶠᵍʰʲᵏˡᵐᵒᵖʳˢᵗᵘᵛʷᶻᵀ");
const SUB: (&str, &str) = ("0123456789+-=()aehijklmnoprstuvx", "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ");
const BLACKBOARD: (&str, &str) = ("RNZQCPE", "ℝℕℤℚℂℙ𝔼");
const SYMBOLS: &[(&str, &str)] = &[
    ("alpha", "α"), ("beta", "β"), ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ε"), ("varepsilon", "ε"), ("zeta", "ζ"), ("eta", "η"),
    ("theta", "θ"), ("vartheta", "ϑ"), ("iota", "ι"), ("kappa", "κ"), ("lambda", "λ"), ("mu", "μ"), ("nu", "ν"), ("xi", "ξ"),
    ("pi", "π"), ("rho", "ρ"), ("sigma", "σ"), ("tau", "τ"), ("upsilon", "υ"), ("phi", "φ"), ("varphi", "φ"), ("chi", "χ"),
    ("psi", "ψ"), ("omega", "ω"), ("Gamma", "Γ"), ("Delta", "Δ"), ("Theta", "Θ"), ("Lambda", "Λ"), ("Xi", "Ξ"), ("Pi", "Π"),
    ("Sigma", "Σ"), ("Phi", "Φ"), ("Psi", "Ψ"), ("Omega", "Ω"), ("times", "×"), ("cdot", "·"), ("div", "÷"), ("pm", "±"),
    ("mp", "∓"), ("leq", "≤"), ("le", "≤"), ("geq", "≥"), ("ge", "≥"), ("neq", "≠"), ("ne", "≠"), ("approx", "≈"),
    ("equiv", "≡"), ("sim", "∼"), ("propto", "∝"), ("ll", "≪"), ("gg", "≫"), ("infty", "∞"), ("partial", "∂"), ("nabla", "∇"),
    ("sum", "∑"), ("prod", "∏"), ("int", "∫"), ("oint", "∮"), ("in", "∈"), ("notin", "∉"), ("subset", "⊂"), ("subseteq", "⊆"),
    ("supset", "⊃"), ("cup", "∪"), ("cap", "∩"), ("emptyset", "∅"), ("varnothing", "∅"), ("forall", "∀"), ("exists", "∃"), ("neg", "¬"),
    ("land", "∧"), ("wedge", "∧"), ("lor", "∨"), ("vee", "∨"), ("to", "→"), ("rightarrow", "→"), ("leftarrow", "←"), ("Rightarrow", "⇒"),
    ("Leftarrow", "⇐"), ("leftrightarrow", "↔"), ("Leftrightarrow", "⇔"), ("implies", "⟹"), ("iff", "⟺"), ("mapsto", "↦"), ("cdots", "⋯"), ("ldots", "…"),
    ("dots", "…"), ("vdots", "⋮"), ("angle", "∠"), ("perp", "⊥"), ("parallel", "∥"), ("circ", "∘"), ("star", "⋆"), ("oplus", "⊕"),
    ("otimes", "⊗"), ("langle", "⟨"), ("rangle", "⟩"), ("lfloor", "⌊"), ("rfloor", "⌋"), ("lceil", "⌈"), ("rceil", "⌉"), ("ell", "ℓ"),
    ("hbar", "ℏ"), ("aleph", "ℵ"), ("prime", "′"), ("degree", "°"), ("therefore", "∴"), ("because", "∵"), ("mid", "∣"), ("setminus", "∖"),
    ("top", "⊤"), ("bot", "⊥"), ("vdash", "⊢"), ("models", "⊨"), ("lVert", "‖"), ("rVert", "‖"),
];

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub level: u8,
}

#[derive(PartialEq, Debug)]
pub enum Piece {
    Text(Vec<(String, Style)>),
    Code { lang: String, text: String },
    Table(Vec<Vec<String>>),
}

impl Style {
    fn attrs(self, size: f32) -> Attrs<'static> {
        let mut a = attrs(if self.code { Font::Mono } else { Font::Text });
        if self.bold {
            a = a.weight(Weight::BOLD);
        }
        if self.italic {
            a = a.style(glyphon::Style::Italic);
        }
        if self.level > 0 {
            let z = (size * SCALES[self.level as usize]).round();
            a = a.metrics(Metrics::new(z, (z * LINE).round()));
        }
        a
    }
}

#[derive(Default)]
struct Builder {
    out: Vec<Piece>,
    runs: Vec<(String, Style)>,
    pending: u8,
    table: Option<Vec<Vec<String>>>,
}

impl Builder {
    fn add(&mut self, text: &str, style: Style) {
        match self.runs.last_mut() {
            Some((t, s)) if *s == style => t.push_str(text),
            _ => self.runs.push((text.into(), style)),
        }
    }

    /// `pending` is the break owed before the next text: 1 a new line, 2 a new line and a short gap.
    fn push(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        if let Some(cell) = self.table.as_mut().and_then(|t| t.last_mut()).and_then(|r| r.last_mut()) {
            return cell.push_str(text);
        }
        if !self.runs.is_empty() && self.pending > 0 {
            self.add("\n", style);
            if self.pending == 2 {
                self.add("\u{a0}\n", Style { level: GAP, ..Style::default() });
            }
        }
        self.pending = 0;
        self.add(text, style);
    }

    fn end(&mut self, kind: u8) {
        self.pending = self.pending.max(kind);
    }

    fn flush(&mut self) {
        if !self.runs.is_empty() {
            self.out.push(Piece::Text(std::mem::take(&mut self.runs)));
        }
        self.pending = 0;
    }
}

fn pairs(text: &str, open: &str, close: &str, mark: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(open) {
        let Some((inner, tail)) = after.split_once(close) else { break };
        out.extend([before, mark, inner.trim(), mark]);
        rest = tail;
    }
    out + rest
}

/// `\( \)` and `\[ \]` become the `$` and `$$` the parser knows, outside code.
fn math_delimiters(src: &str) -> Cow<'_, str> {
    if !src.contains("\\(") && !src.contains("\\[") {
        return src.into();
    }
    let mut out = String::new();
    let mut prose = String::new();
    let convert = |prose: &mut String, out: &mut String| {
        for (i, part) in std::mem::take(prose).split('`').enumerate() {
            out.push_str(if i > 0 { "`" } else { "" });
            out.push_str(&if i % 2 == 0 { pairs(&pairs(part, "\\[", "\\]", "$$"), "\\(", "\\)", "$") } else { part.to_string() });
        }
    };
    let mut fenced = false;
    for line in src.split_inclusive('\n') {
        let fence = line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~");
        if fence || fenced {
            convert(&mut prose, &mut out);
            out.push_str(line);
            fenced ^= fence;
        } else {
            prose.push_str(line);
        }
    }
    convert(&mut prose, &mut out);
    out.into()
}

pub fn parse(src: &str) -> Vec<Piece> {
    let src = math_delimiters(src);
    let mut b = Builder::default();
    let mut style = Style::default();
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut code: Option<(String, String)> = None;
    let mut quotes = 0;
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_MATH;
    for event in Parser::new_ext(&src, options) {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(l) => l.split_whitespace().next().unwrap_or_default().to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                code = Some((lang, String::new()));
            }
            Event::End(TagEnd::CodeBlock) => {
                b.flush();
                b.out.extend(code.take().map(|(lang, text)| Piece::Code { lang, text: text.trim_end().into() }));
            }
            Event::Text(t) => match &mut code {
                Some(c) => c.1.push_str(&t),
                None => b.push(&t, style),
            },
            Event::Html(t) | Event::InlineHtml(t) => b.push(&t, style),
            Event::Code(t) => b.push(&t, Style { code: true, ..style }),
            Event::InlineMath(t) => b.push(&latex(&t), Style { italic: true, ..style }),
            Event::DisplayMath(t) => {
                b.end(1);
                b.push(&latex(&t), Style { italic: true, ..style });
                b.end(1);
            }
            Event::SoftBreak => b.push(" ", style),
            Event::HardBreak => b.push("\n", style),
            Event::Rule => {
                b.end(2);
                b.push(RULE, style);
                b.end(2);
            }
            Event::TaskListMarker(done) => b.push(if done { "☑ " } else { "☐ " }, style),
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    let level = match level {
                        HeadingLevel::H1 => 3,
                        HeadingLevel::H2 => 2,
                        _ => 1,
                    };
                    style = Style { bold: true, level, ..style };
                }
                Tag::Strong => style.bold = true,
                Tag::Emphasis => style.italic = true,
                Tag::BlockQuote(_) => (quotes, style.italic) = (quotes + 1, true),
                Tag::Paragraph if quotes > 0 => b.push("▎ ", style),
                Tag::List(first) => {
                    b.end(if lists.is_empty() { 0 } else { 1 });
                    lists.push(first);
                }
                Tag::Item => {
                    let depth = "  ".repeat(lists.len().saturating_sub(1));
                    let mark = match lists.last_mut() {
                        Some(Some(n)) => {
                            *n += 1;
                            format!("{}. ", *n - 1)
                        }
                        _ => "• ".into(),
                    };
                    b.push(&format!("{depth}{mark}"), style);
                }
                Tag::Table(_) => {
                    b.flush();
                    b.table = Some(Vec::new());
                }
                Tag::TableHead | Tag::TableRow => b.table.iter_mut().for_each(|t| t.push(Vec::new())),
                Tag::TableCell => b.table.iter_mut().filter_map(|t| t.last_mut()).for_each(|r| r.push(String::new())),
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph => b.end(if lists.is_empty() { 2 } else { 1 }),
                TagEnd::Heading(_) => {
                    style = Style { italic: quotes > 0, ..Style::default() };
                    b.end(1);
                }
                TagEnd::Strong => style.bold = style.level > 0,
                TagEnd::Emphasis => style.italic = quotes > 0,
                TagEnd::BlockQuote(_) => {
                    quotes -= 1;
                    style.italic = quotes > 0;
                    b.end(2);
                }
                TagEnd::Item => b.end(1),
                TagEnd::List(_) => {
                    lists.pop();
                    b.end(if lists.is_empty() { 2 } else { 1 });
                }
                TagEnd::Table => b.out.extend(b.table.take().map(Piece::Table)),
                _ => {}
            },
            _ => {}
        }
    }
    b.flush();
    b.out
}

/// The text of a message with its markup removed, for one-line previews.
pub fn plain(src: &str) -> String {
    let lines = parse(src).into_iter().map(|p| match p {
        Piece::Text(runs) => runs.into_iter().filter(|r| r.1.level != GAP).map(|r| r.0).collect(),
        Piece::Code { text, .. } => text,
        Piece::Table(rows) => rows.iter().map(|r| r.join("  ")).collect::<Vec<_>>().join("\n"),
    });
    lines.collect::<Vec<String>>().join("\n")
}

fn wrap(arg: &str) -> String {
    if arg.chars().count() <= 1 || arg.chars().all(|c| c.is_alphanumeric() || c == '.') { arg.into() } else { format!("({arg})") }
}

fn mapped(arg: &str, (from, to): (&str, &str)) -> Option<String> {
    arg.chars().map(|c| from.chars().position(|f| f == c).and_then(|i| to.chars().nth(i))).collect()
}

fn command(c: &[char], i: &mut usize) -> String {
    let start = *i;
    while c.get(*i).is_some_and(char::is_ascii_alphabetic) {
        *i += 1;
    }
    if *i == start {
        *i += 1;
        return match c.get(start) {
            Some('\\') => "\n".into(),
            Some(',' | ';' | ':' | ' ') => " ".into(),
            Some('!') | None => String::new(),
            Some(ch) => ch.to_string(),
        };
    }
    let name: String = c[start..*i].iter().collect();
    match name.as_str() {
        "frac" | "dfrac" | "tfrac" => {
            let (a, b) = (atom(c, i), atom(c, i));
            format!("{}/{}", wrap(&a), wrap(&b))
        }
        "sqrt" => {
            if c.get(*i) == Some(&'[') {
                *i += c[*i..].iter().position(|ch| *ch == ']').map_or(0, |n| n + 1);
            }
            format!("√{}", wrap(&atom(c, i)))
        }
        "text" | "mathrm" | "mathbf" | "mathit" | "mathcal" | "mathsf" | "mathtt" | "textbf" | "textit" | "operatorname" | "boldsymbol" => atom(c, i),
        "mathbb" => {
            let arg = atom(c, i);
            mapped(&arg, BLACKBOARD).unwrap_or(arg)
        }
        "begin" | "end" => {
            atom(c, i);
            String::new()
        }
        "left" | "right" | "big" | "Big" | "bigg" | "Bigg" | "displaystyle" | "limits" | "nolimits" => String::new(),
        "quad" | "qquad" => "  ".into(),
        _ => SYMBOLS.iter().find(|s| s.0 == name).map_or(name.clone(), |s| s.1.into()),
    }
}

fn atom(c: &[char], i: &mut usize) -> String {
    while c.get(*i) == Some(&' ') {
        *i += 1;
    }
    *i += 1;
    match c.get(*i - 1) {
        Some('{') => group(c, i, true),
        Some('\\') => command(c, i),
        Some(ch) => ch.to_string(),
        None => String::new(),
    }
}

fn group(c: &[char], i: &mut usize, braced: bool) -> String {
    let mut out = String::new();
    while let Some(&ch) = c.get(*i) {
        *i += 1;
        match ch {
            '}' if braced => break,
            '{' => out.push_str(&group(c, i, true)),
            '^' | '_' => {
                let arg = atom(c, i);
                match mapped(&arg, if ch == '^' { SUPER } else { SUB }) {
                    Some(script) => out.push_str(&script),
                    None if arg.chars().count() > 1 => out.push_str(&format!("{ch}({arg})")),
                    None => out.extend([ch.to_string(), arg]),
                }
            }
            '\\' => out.push_str(&command(c, i)),
            '&' => out.push_str("  "),
            '~' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
}

// shortcut: LaTeX maths becomes one line of Unicode (fractions as a/b), typeset it in two dimensions if stacked fractions or matrices matter
pub fn latex(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let lines: Vec<String> = group(&chars, &mut 0, false).lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    lines.join("\n").trim().to_string()
}

impl Ui {
    fn doc(&mut self, text: &str) -> (TextKey, Rc<Vec<Piece>>) {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        let key = hasher.finish();
        let d = self.docs.entry(key).or_insert_with(|| (Rc::new(parse(text)), true));
        d.1 = true;
        (key, d.0.clone())
    }

    fn rich(&mut self, seed: (TextKey, usize), runs: &[(String, Style)], size: f32, wrap: f32) -> (TextKey, Vec2) {
        let mut hasher = DefaultHasher::new();
        (seed, (size * 16.0) as u32, wrap as u32).hash(&mut hasher);
        let key = hasher.finish();
        let fonts = &mut self.fonts;
        let c = self.cache.entry(key).or_insert_with(|| {
            let line = (size * PROSE).round();
            let mut buffer = Buffer::new(fonts, Metrics::new(size, line));
            buffer.set_size(Some(wrap), None);
            buffer.set_rich_text(runs.iter().map(|(t, s)| (t.as_str(), s.attrs(size))), &attrs(Font::Text), Shaping::Advanced, None);
            buffer.shape_until_scroll(fonts, false);
            Cached { size: extent(&buffer, line), buffer, used: true }
        });
        c.used = true;
        (key, c.size)
    }

    pub fn markdown_height(&mut self, text: &str, size: f32, wrap: f32) -> f32 {
        self.lay(text, Vec2::ZERO, size, TEXT, wrap, None)
    }

    /// A message drawn from its Markdown: styled, selectable text and code blocks with a copy button.
    pub fn markdown(&mut self, text: &str, pos: Vec2, size: f32, color: [u8; 4], wrap: f32, clip: Rect) -> f32 {
        self.lay(text, pos, size, color, wrap, Some(clip))
    }

    // shortcut: wrapped list lines start at the margin and a table wider than the message squeezes its columns and clips cells, give those their own layout if it reads badly
    fn lay(&mut self, text: &str, pos: Vec2, size: f32, color: [u8; 4], wrap: f32, draw: Option<Rect>) -> f32 {
        let (doc_key, doc) = self.doc(text);
        let (small, pad, head, gap) = (self.px(12.0), self.px(10.0), self.px(26.0), self.px(8.0));
        let mut y = pos.y;
        for (i, piece) in doc.iter().enumerate() {
            y += if i > 0 { gap } else { 0.0 };
            match piece {
                Piece::Text(runs) => {
                    let (key, extent) = self.rich((doc_key, i), runs, size, wrap);
                    if let Some(clip) = draw {
                        self.select(key, extent, Vec2::new(pos.x, y), color, clip);
                    }
                    y += extent.y;
                }
                Piece::Code { lang, text } => {
                    let (key, extent) = self.cached(text, small, Font::Mono, wrap - pad * 2.0);
                    let card = Rect::new(pos.x, y, wrap, head + extent.y + pad);
                    y += card.h;
                    let Some(clip) = draw.filter(|clip| card.overlaps(clip)) else { continue };
                    let shown = card.intersect(&clip);
                    let fade = (1.0 - (card.h - shown.h) / self.px(12.0)).clamp(0.0, 1.0);
                    if fade > 0.0 {
                        let r = [shown.x, shown.y, shown.w, shown.h];
                        self.quads.push(super::Quad { rect: r, color: [0.0; 4], border: CODE, params: [self.px(7.0), self.px(1.0), 0.0, self.alpha * fade], extra: [0.0; 4] });
                    }
                    self.text_in(lang, Rect::new(card.x + pad, card.y, card.w, head), self.px(11.0), DIM, Font::Text, Some(clip));
                    let copy = Rect::new(card.x + card.w - self.px(30.0), card.y + self.px(3.0), self.px(26.0), head - self.px(6.0));
                    if copy.intersect(&clip) == copy {
                        let done = self.copied.is_some_and(|c| c.0 == key && self.time - c.1 < COPIED_SECONDS);
                        if self.button(copy) {
                            if let Some(mut board) = input::clipboard() {
                                let _ = board.set_text(text.clone());
                            }
                            self.copied = Some((key, self.time));
                        }
                        self.hint(copy, if done { "Copied" } else { "Copy code" });
                        self.describe(format!("copy:{key}"), accesskit::Role::Button, "Copy code", copy);
                        let tone = if self.hovered(copy) { TEXT } else { DIM };
                        self.morph(&format!("code-copy:{key}"), (COPY, tone), (COPIED, tone), done, copy, small);
                    }
                    self.select(key, extent, Vec2::new(card.x + pad, card.y + head), color, clip);
                }
                Piece::Table(rows) => {
                    let (row_h, space) = ((size * PROSE).round(), self.px(18.0));
                    let font = |r: usize| if r == 0 { Font::Label } else { Font::Text };
                    let mut widths: Vec<f32> = Vec::new();
                    for (r, row) in rows.iter().enumerate() {
                        widths.resize(widths.len().max(row.len()), 0.0);
                        for (c, cell) in row.iter().enumerate() {
                            widths[c] = widths[c].max(self.measure(cell, size, font(r)).ceil());
                        }
                    }
                    let gaps = space * widths.len().saturating_sub(1) as f32;
                    let fit = ((wrap - gaps) / widths.iter().sum::<f32>()).min(1.0);
                    for (r, row) in rows.iter().enumerate() {
                        if let Some(clip) = draw {
                            let mut x = pos.x;
                            for (c, cell) in row.iter().enumerate() {
                                let w = (widths[c] * fit).floor();
                                let (key, extent) = self.cached(cell, size, font(r), 0.0);
                                let at = Vec2::new(x, y + ((row_h - extent.y) * 0.5).round());
                                self.select(key, extent, at, if r == 0 { DIM } else { color }, Rect::new(x, y, w, row_h).intersect(&clip));
                                x += w + space;
                            }
                        }
                        y += row_h;
                        if r == 0 {
                            let w = (widths.iter().sum::<f32>() * fit + gaps).min(wrap);
                            let hair = draw.map_or(Rect::default(), |clip| Rect::new(pos.x, (y + self.px(3.0)).round(), w, self.px(1.0)).intersect(&clip));
                            if hair.h > 0.0 {
                                self.fill(hair, 0.0, super::BORDER);
                            }
                            y += self.px(7.0);
                        }
                    }
                }
            }
        }
        y - pos.y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(src: &str) -> Vec<String> {
        parse(src).into_iter().map(|p| match p {
            Piece::Text(runs) => runs.into_iter().map(|r| r.0).collect(),
            Piece::Code { lang, text } => format!("<{lang}>{text}"),
            Piece::Table(rows) => rows.iter().map(|r| r.join(" | ")).collect::<Vec<_>>().join("\n"),
        }).collect()
    }

    #[test]
    fn markdown_becomes_styled_runs_and_code_pieces() {
        let doc = parse("# Title\nSome **bold** and `code`.\n\n- one\n- two\n\n```rust\nfn main() {}\n```\nafter");
        let Piece::Text(runs) = &doc[0] else { panic!("text first") };
        assert_eq!(runs[0], ("Title".into(), Style { bold: true, level: 3, ..Style::default() }));
        assert!(runs.contains(&("bold".into(), Style { bold: true, ..Style::default() })));
        assert!(runs.contains(&("code".into(), Style { code: true, ..Style::default() })));
        assert_eq!(doc[1], Piece::Code { lang: "rust".into(), text: "fn main() {}".into() });
        assert_eq!(texts("# Title\nSome **bold** and `code`.\n\n- one\n- two\n\n```rust\nfn main() {}\n```\nafter"), [
            "Title\nSome bold and code.\n\u{a0}\n• one\n• two",
            "<rust>fn main() {}",
            "after",
        ]);
        assert_eq!(texts("1. a\n2. b\n   - c\n\n| x | y |\n|---|---|\n| `1` | 2 |"), ["1. a\n2. b\n  • c", "x | y\n1 | 2"]);
        assert_eq!(plain("**Done.** See `main.rs`"), "Done. See main.rs");
        assert_eq!(texts("a_b_c and 2 * 3 * 4"), ["a_b_c and 2 * 3 * 4"], "stray markers stay as typed");
    }

    #[test]
    fn latex_reads_as_unicode() {
        assert_eq!(latex(r"\frac{a}{b} + x^2 \leq \alpha_i \cdot \sqrt{n}"), "a/b + x² ≤ αᵢ · √n");
        assert_eq!(latex(r"\frac{a+b}{2} \to \infty, \mathbb{R}^{n}"), "(a+b)/2 → ∞, ℝⁿ");
        assert_eq!(latex(r"e^{i\pi} + 1 = 0"), "e^(iπ) + 1 = 0");
        assert_eq!(latex(r"\sum_{k=0}^{n} k \text{ items} \left( x \right)"), "∑ₖ₌₀ⁿ k items ( x )");
        assert_eq!(texts(r"Euler: \( e^{x} \) and $x_1$, but `\(raw\)` and $5 stay."), ["Euler: eˣ and x₁, but \\(raw\\) and $5 stay."]);
        assert_eq!(texts("\\[\nx = \\frac{1}{2}\n\\]"), ["x = 1/2"]);
        for (from, to) in [SUPER, SUB, BLACKBOARD] {
            assert_eq!(from.chars().count(), to.chars().count());
        }
    }

    #[test]
    fn a_message_lays_out_text_and_code_with_a_copy_button() {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        let src = "Intro\n\n```sh\ncargo test\n```";
        let clip = Rect::new(0.0, 0.0, 800.0, 600.0);
        let h = ui.markdown(src, Vec2::new(20.0, 20.0), 13.0, TEXT, 400.0, clip);
        assert_eq!(h, ui.markdown_height(src, 13.0, 400.0));
        assert!(h > 13.0 * LINE * 2.0 + 26.0, "text, a header row and the code: {h}");
        assert!(ui.access.iter().any(|a| a.key.starts_with("copy:")));
        let gap = ui.markdown_height("one\n\ntwo", 13.0, 400.0);
        assert!(gap > 17.0 * 2.0 && gap < 17.0 * 3.0, "paragraphs sit a short gap apart: {gap}");
    }

    #[test]
    fn a_table_lines_up_its_columns_under_a_hairline() {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        let src = "| a | long header |\n|---|---|\n| a wide first cell | b |";
        let h = ui.markdown(src, Vec2::new(20.0, 20.0), 13.0, TEXT, 400.0, Rect::new(0.0, 0.0, 800.0, 600.0));
        assert_eq!(h, ui.markdown_height(src, 13.0, 400.0));
        let mut xs: Vec<f32> = ui.texts.iter().map(|t| t.pos.x).collect();
        xs.sort_by(f32::total_cmp);
        xs.dedup();
        assert_eq!(xs.len(), 2, "two columns: {xs:?}");
        assert!(xs[1] > 20.0 + ui.measure("a wide first cell", 13.0, Font::Text), "the second column starts past the widest first cell");
        assert_eq!(ui.quads.len(), 1, "one hairline under the header");
    }
}
