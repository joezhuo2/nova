use super::{Cached, DIM, Font, LINE, Rect, Src, TEXT, TextKey, Ui, YOU, attrs, extent, input, syntax};
use glam::Vec2;
use glyphon::{Attrs, Buffer, Color, Metrics, Shaping, Weight};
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
    /// One more than the place of its address in the document's links, 0 outside a link.
    pub link: u16,
}

#[derive(PartialEq, Debug)]
pub enum Piece {
    Text(Vec<(String, Style)>),
    Code { lang: String, text: String },
    Table(Vec<Vec<String>>),
}

impl Style {
    fn attrs(self, size: f32, tinted: bool) -> Attrs<'static> {
        let mut a = attrs(if self.code { Font::Mono } else { Font::Text });
        if tinted && self.link > 0 {
            a = a.color(Color::rgba(YOU[0], YOU[1], YOU[2], YOU[3]));
        }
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
    links: Vec<String>,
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
        let mut runs = Vec::new();
        for (text, style) in std::mem::take(&mut self.runs) {
            let mut rest = text.as_str();
            while style.link == 0 && !style.code {
                let Some(at) = rest.find("https://").into_iter().chain(rest.find("http://")).min() else { break };
                let end = rest[at..].find(|c: char| c.is_whitespace() || "<>\"'`)]".contains(c)).map_or(rest.len(), |n| at + n);
                let url = rest[at..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
                self.links.push(url.into());
                runs.extend([(rest[..at].to_string(), style), (url.to_string(), Style { link: self.links.len() as u16, ..style })]);
                rest = &rest[at + url.len()..];
            }
            runs.push((rest.to_string(), style));
        }
        runs.retain(|r| !r.0.is_empty());
        if !runs.is_empty() {
            self.out.push(Piece::Text(runs));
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
    parse_links(src).0
}

/// The pieces of a message and the addresses its links point at.
pub fn parse_links(src: &str) -> (Vec<Piece>, Vec<String>) {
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
                Tag::Link { dest_url, .. } => {
                    b.links.push(dest_url.to_string());
                    style.link = b.links.len() as u16;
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
                TagEnd::Link => style.link = 0,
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
    (b.out, b.links)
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
    fn doc(&mut self, text: &str) -> (TextKey, Rc<(Vec<Piece>, Vec<String>)>) {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        let key = hasher.finish();
        let d = self.docs.entry(key).or_insert_with(|| (Rc::new(parse_links(text)), true));
        d.1 = true;
        (key, d.0.clone())
    }

    fn rich(&mut self, seed: (TextKey, usize), runs: &[(String, Style)], size: f32, wrap: f32) -> (TextKey, Vec2) {
        // glyph colours do not fade with the card, so a fading card draws its links plain
        let tinted = self.alpha >= 0.99 && runs.iter().any(|r| r.1.link > 0);
        let mut hasher = DefaultHasher::new();
        (seed, (size * 16.0) as u32, wrap as u32, tinted).hash(&mut hasher);
        let key = hasher.finish();
        let fonts = &mut self.fonts;
        let c = self.cache.entry(key).or_insert_with(|| {
            let line = (size * PROSE).round();
            let mut buffer = Buffer::new(fonts, Metrics::new(size, line));
            buffer.set_size(Some(wrap), None);
            buffer.set_rich_text(runs.iter().map(|(t, s)| (t.as_str(), s.attrs(size, tinted))), &attrs(Font::Text), Shaping::Advanced, None);
            buffer.shape_until_scroll(fonts, false);
            Cached { size: extent(&buffer, line), buffer, used: true }
        });
        c.used = true;
        (key, c.size)
    }

    fn code(&mut self, text: &str, lang: &str, size: f32, wrap: f32) -> (TextKey, Vec2) {
        // glyph colours do not fade with the card, so a fading card draws its code plain
        if self.alpha < 0.99 {
            return self.cached(text, size, Font::Mono, wrap);
        }
        let mut hasher = DefaultHasher::new();
        (text, lang, (size * 16.0) as u32, wrap as u32, "code").hash(&mut hasher);
        let key = hasher.finish();
        let fonts = &mut self.fonts;
        let c = self.cache.entry(key).or_insert_with(|| {
            let line = (size * LINE).round();
            let mut buffer = Buffer::new(fonts, Metrics::new(size, line));
            buffer.set_size((wrap > 0.0).then_some(wrap), None);
            let mut at = 0;
            let runs = syntax::spans(text, lang).into_iter().map(|(end, tone)| {
                let run = &text[std::mem::replace(&mut at, end)..end];
                (run, tone.color().map_or(attrs(Font::Mono), |c| attrs(Font::Mono).color(Color::rgba(c[0], c[1], c[2], c[3]))))
            });
            buffer.set_rich_text(runs, &attrs(Font::Mono), Shaping::Advanced, None);
            buffer.shape_until_scroll(fonts, false);
            Cached { size: extent(&buffer, line), buffer, used: true }
        });
        c.used = true;
        (key, c.size)
    }

    /// One line of code in the colours of `lang`, a fence label or a file extension.
    pub fn code_in(&mut self, text: &str, lang: &str, row: Rect, size: f32, color: [u8; 4], clip: Rect) {
        let key = self.code(text, lang, size, 0.0).0;
        let color = self.faded(color);
        self.push_text(Src::Label(key), Vec2::new(row.x, row.y + (row.h - (size * LINE).round()) * 0.5), clip, color);
    }

    fn link_at(&self, key: TextKey, pos: Vec2, runs: &[(String, Style)]) -> Option<(u16, Rect)> {
        let p = self.input.cursor.filter(|_| runs.iter().any(|r| r.1.link > 0))?;
        let (x, y) = (p.x - pos.x, p.y - pos.y);
        let run = self.cache[&key].buffer.layout_runs().find(|r| y >= r.line_top && y < r.line_top + r.line_height)?;
        let glyph = run.glyphs.iter().find(|g| x >= g.x && x < g.x + g.w)?;
        let (mut line, mut column) = (0, 0);
        for (text, style) in runs {
            for part in text.split_inclusive('\n') {
                let body = part.trim_end_matches('\n');
                if line == run.line_i && (column..column + body.len()).contains(&glyph.start) {
                    return (style.link > 0).then(|| (style.link, Rect::new(pos.x + glyph.x, pos.y + run.line_top, glyph.w, run.line_height)));
                }
                (line, column) = if part.len() > body.len() { (line + 1, 0) } else { (line, column + body.len()) };
            }
        }
        None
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
        let mut hasher = DefaultHasher::new();
        (doc_key, size.to_bits(), wrap.to_bits(), self.scale.to_bits(), self.alpha >= 0.99).hash(&mut hasher);
        let memo = hasher.finish();
        // a remembered height still marks its shaped pieces used, so a row scrolling into view finds them shaped
        if let Some(h) = self.heights.get_mut(&memo).filter(|_| draw.is_none()) {
            h.2 = true;
            h.1.iter().for_each(|k| _ = self.cache.get_mut(k).map(|c| c.used = true));
            return h.0;
        }
        let mut keys = Vec::new();
        let (small, pad, head, gap) = (self.px(12.0), self.px(10.0), self.px(26.0), self.px(8.0));
        let mut y = pos.y;
        for (i, piece) in doc.0.iter().enumerate() {
            y += if i > 0 { gap } else { 0.0 };
            match piece {
                Piece::Text(runs) => {
                    let (key, extent) = self.rich((doc_key, i), runs, size, wrap);
                    keys.push(key);
                    if let Some(clip) = draw {
                        let over = self.link_at(key, Vec2::new(pos.x, y), runs).map(|(n, at)| (&doc.1[n as usize - 1], at.intersect(&clip))).filter(|l| l.1.h > 0.0);
                        if let Some((url, at)) = over {
                            let opens = (url.starts_with("https://") || url.starts_with("http://")) && !url.contains(|c: char| c.is_whitespace() || c.is_control());
                            self.hint(at, &if opens { format!("Open {url}") } else { url.clone() });
                            self.describe(format!("link:{key}"), accesskit::Role::Link, url.clone(), at);
                            if opens && self.clicked(at) {
                                self.link = Some(url.clone());
                            }
                        }
                        self.select(key, extent, Vec2::new(pos.x, y), color, clip);
                    }
                    y += extent.y;
                }
                Piece::Code { lang, text } => {
                    let (key, extent) = self.code(text, lang, small, wrap - pad * 2.0);
                    keys.push(key);
                    let card = Rect::new(pos.x, y, wrap, head + extent.y + pad);
                    y += card.h;
                    let Some(clip) = draw.filter(|clip| card.overlaps(clip)) else { continue };
                    self.fill(card.intersect(&clip), self.px(7.0), super::BUBBLE);
                    self.text_in(lang, Rect::new(card.x + pad, card.y, card.w, head), self.px(11.0), DIM, Font::Text, Some(clip));
                    let top = (card.y + self.px(3.0)).max(clip.y + self.px(3.0)).min(card.y + card.h - head + self.px(3.0));
                    let copy = Rect::new(card.x + card.w - self.px(30.0), top, self.px(26.0), head - self.px(6.0));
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
                            let (key, extent) = self.cached(cell, size, font(r), 0.0);
                            keys.push(key);
                            widths[c] = widths[c].max(extent.x.ceil());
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
        if draw.is_none() {
            self.heights.insert(memo, (y - pos.y, keys, true));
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
    fn links_keep_their_address_and_a_bare_address_becomes_one() {
        let (doc, links) = parse_links("See [the docs](https://example.com/docs) or https://example.com/a_b_c?x=1. Not `https://code.example`.");
        assert_eq!(links, ["https://example.com/docs", "https://example.com/a_b_c?x=1"]);
        let Piece::Text(runs) = &doc[0] else { panic!("text first") };
        let linked: Vec<(&str, u16)> = runs.iter().filter(|r| r.1.link > 0).map(|r| (r.0.as_str(), r.1.link)).collect();
        assert_eq!(linked, [("the docs", 1), ("https://example.com/a_b_c?x=1", 2)]);
        assert_eq!(plain("[the docs](https://example.com/docs)."), "the docs.");
    }

    #[test]
    fn clicking_a_link_hands_its_address_to_the_shell() {
        let mut ui = Ui::new();
        let clip = Rect::new(0.0, 0.0, 800.0, 600.0);
        let src = "Plain words then [the docs](https://example.com/docs)";
        let draw = |ui: &mut Ui, x: f32, pressed: bool| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(x, 28.0)), pressed);
            ui.markdown(src, Vec2::new(20.0, 20.0), 13.0, TEXT, 400.0, clip);
            ui.end();
        };
        let words = ui.measure("Plain words then ", 13.0, Font::Text);
        draw(&mut ui, 20.0 + words * 0.5, true);
        assert_eq!(ui.link, None, "the words before the link are not part of it");
        draw(&mut ui, 20.0 + words + 10.0, false);
        assert!(ui.access.iter().any(|a| a.label == "https://example.com/docs") && ui.link.is_none(), "hovering names the address");
        draw(&mut ui, 20.0 + words + 10.0, true);
        assert_eq!(ui.link.as_deref(), Some("https://example.com/docs"));
    }

    #[test]
    fn code_blocks_are_coloured_by_their_language_and_keep_their_size() {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        let (plain, size) = ui.cached("let x = 1; // one", 12.0, Font::Mono, 300.0);
        let (key, coloured) = ui.code("let x = 1; // one", "rust", 12.0, 300.0);
        assert!(key != plain && coloured == size, "colour changes no layout");
        let tones: std::collections::HashSet<_> = ui.cache[&key].buffer.layout_runs().flat_map(|r| r.glyphs.iter().map(|g| g.color_opt.map(|c| c.0))).collect();
        assert_eq!(tones.len(), 4, "keyword, number, comment and plain text");
        ui.alpha = 0.5;
        assert_eq!(ui.code("let x = 1; // one", "rust", 12.0, 300.0).0, plain, "a fading card draws plain code");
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

    #[test]
    fn a_remembered_height_changes_with_the_text_and_the_width() {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        let long = "a sentence that wraps onto more lines when the message is narrow ".repeat(4);
        let wide = ui.markdown_height(&long, 13.0, 400.0);
        assert_eq!(wide, ui.markdown_height(&long, 13.0, 400.0));
        assert!(ui.markdown_height(&long, 13.0, 200.0) > wide, "a narrower message is taller");
        assert!(ui.markdown_height(&format!("{long}\n\n```sh\nls\n```"), 13.0, 400.0) > wide, "added code makes it taller");
        ui.end();
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        assert_eq!(wide, ui.markdown_height(&long, 13.0, 400.0));
        ui.end();
        ui.end();
        assert!(ui.heights.is_empty() && ui.cache.is_empty(), "an unused height and its shaped text are dropped");
    }
}
