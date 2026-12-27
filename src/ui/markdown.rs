use super::{DIM, Font, LINE, Rect, Src, TEXT, TextKey, Ui, attrs, diagram, input, math, media, syntax, ROUND, ROW_LIST, S12, S16, S8};
use glam::Vec2;
use glyphon::{Attrs, Buffer, Color, Metrics, Shaping, Weight};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::borrow::Cow;
use std::hash::{Hash, Hasher};
use std::path::Path;
use crate::privacy;
use std::rc::Rc;

const COPY: &str = "\u{E8C8}";
const COPIED: &str = "\u{E73E}";
const SOURCE: &str = "\u{E943}";
const PICTURE: &str = "\u{E91B}";
const PLAY: &str = "\u{E76C}";
const RUN: &str = "\u{E756}";
const COPIED_SECONDS: f32 = 1.5;
pub(super) const RULE: &str = "────────────────";
pub(super) const GAP: u8 = 4;
pub(super) const PROSE: f32 = 1.5;
const PARAGRAPHS: usize = 2000;
const SCALES: [f32; 5] = [1.0, 1.08, 1.2, 1.38, 0.45];
const IMAGE_HEIGHT: f32 = 360.0;
const SLOT: &str = "\u{FFFC}";
const LINK: usize = usize::MAX;
const STRIKE: usize = LINK - 1;
const BOTH: usize = LINK - 2;
const ELLIPSIS: &str = "…";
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

#[derive(Clone, Copy, Default, PartialEq, Hash, Debug)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub level: u8,
    /// One more than the place of its address in the document's links, 0 outside a link.
    pub link: u16,
    /// The run's text is TeX, typeset in the line.
    pub math: bool,
}

#[derive(PartialEq, Debug)]
pub enum Piece {
    Text(Vec<(String, Style)>),
    Code { lang: String, text: String },
    Table(Vec<Vec<String>>),
    Image { alt: String, src: String },
    Math(String),
}

impl Style {
    fn size(self, size: f32) -> f32 {
        if self.level > 0 { (size * SCALES[self.level as usize]).round() } else { size }
    }

    fn attrs(self, size: f32) -> Attrs<'static> {
        let mut a = attrs(if self.code { Font::Mono } else { Font::Text });
        if self.link > 0 {
            a = a.metadata(if self.strike { BOTH } else { LINK });
        } else if self.strike {
            a = a.metadata(STRIKE);
        }
        if self.bold {
            a = a.weight(Weight::BOLD);
        }
        if self.italic {
            a = a.style(glyphon::Style::Italic);
        }
        if self.level > 0 {
            let z = self.size(size);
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
            Some((t, s)) if *s == style && !style.math => t.push_str(text),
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
            self.add("\n", Style { math: false, ..style });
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
            while style.link == 0 && !style.code && !style.math {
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

fn ink(c: [u8; 4]) -> [f32; 4] {
    crate::scene::srgb(u32::from_be_bytes([0, c[0], c[1], c[2]])).extend(c[3] as f32 / 255.0).to_array()
}

pub(super) fn paragraphs(runs: &[(String, Style)]) -> Vec<Cow<'_, [(String, Style)]>> {
    let mut cuts = Vec::new();
    let mut len = 0;
    for (i, r) in runs.iter().enumerate() {
        if r.1.level == GAP && len >= PARAGRAPHS {
            cuts.push(i);
            len = 0;
        }
        len += r.0.len();
    }
    if cuts.is_empty() {
        return vec![runs.into()];
    }
    let starts = std::iter::once(0).chain(cuts.iter().copied());
    starts.zip(cuts.iter().copied().chain([runs.len()])).map(|(a, b)| {
        let mut part = runs[a..b].to_vec();
        if b < runs.len() {
            if let Some(r) = part.last_mut().filter(|r| r.0.ends_with('\n')) {
                r.0.pop();
            }
            part.retain(|r| !r.0.is_empty());
        }
        part.into()
    }).collect()
}

fn pairs(text: &str, open: &str, close: &str, mark: &str) -> String {    let mut out = String::new();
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

// a control character, so no Markdown link address can forge a resolved file link
pub const LOCAL: &str = "\u{1}";

fn number(s: &str) -> Option<u32> {
    s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse().ok()).flatten()
}

pub fn file_ref(token: &str) -> Option<(&str, u32, u32)> {
    let (mut path, mut at) = (token, (0, 0));
    if let Some((p, n)) = token.rsplit_once("#L").and_then(|(p, n)| Some((p, number(n.split(['-', 'C']).next()?)?))) {
        (path, at) = (p, (n, 0));
    } else {
        for _ in 0..2 {
            let Some((p, n)) = path.rsplit_once(':').and_then(|(p, n)| Some((p, number(n)?))) else { break };
            (path, at) = (p, (n, at.0));
        }
    }
    let name = path.rsplit(['/', '\\']).next()?;
    let ext = name.rsplit_once('.').map(|e| e.1);
    let named = ext.is_some_and(|e| e.len() <= 10 && e.chars().all(|c| c.is_ascii_alphanumeric()) && e.chars().any(|c| c.is_ascii_alphabetic()));
    let far = path.contains("://") || path.contains("::") || path.starts_with(r"\\") || path.starts_with("//");
    (!path.is_empty() && !far && (named || path.contains(['/', '\\']))).then_some((path, at.0, at.1))
}

fn file_refs(text: &str) -> Vec<(usize, usize)> {
    let words = text.split(|c: char| c.is_whitespace() || "\"'`<>()[]{},;|*?!".contains(c));
    let at = |w: &str| w.as_ptr() as usize - text.as_ptr() as usize;
    words.map(|w| w.trim_start_matches('@').trim_end_matches(['.', ':'])).filter(|w| file_ref(w).is_some()).map(|w| (at(w), at(w) + w.len())).collect()
}

pub fn link_files((pieces, links): &mut (Vec<Piece>, Vec<String>), mut resolve: impl FnMut(&str) -> Option<String>) {
    for l in links.iter_mut().filter(|l| !l.starts_with("https://") && !l.starts_with("http://")) {
        if let Some(found) = resolve(l) {
            *l = found;
        }
    }
    for mut piece in std::mem::take(pieces) {
        let mut videos: Vec<String> = Vec::new();
        if let Piece::Text(runs) = &mut piece {
            let mut out = Vec::new();
            for (text, style) in std::mem::take(runs) {
                let mut at = 0;
                for (s, e) in file_refs(&text).into_iter().filter(|_| style.link == 0) {
                    let Some(found) = resolve(&text[s..e]) else { continue };
                    if let Some((path, ..)) = found.strip_prefix(LOCAL).and_then(file_ref).filter(|(p, ..)| media::video(p) && !videos.iter().any(|v| v == p)) {
                        videos.push(path.into());
                    }
                    links.push(found);
                    out.extend([(text[at..s].to_string(), style), (text[s..e].to_string(), Style { link: links.len() as u16, ..style })]);
                    at = e;
                }
                out.push((text[at..].to_string(), style));
            }
            out.retain(|r| !r.0.is_empty());
            *runs = out;
        }
        pieces.push(piece);
        pieces.extend(videos.into_iter().map(|src| Piece::Image { alt: String::new(), src }));
    }
}

const SHELLS: [&str; 12] = ["bash", "sh", "shell", "zsh", "powershell", "ps1", "pwsh", "cmd", "bat", "console", "terminal", "shellsession"];
const COMMANDS: [&str; 17] = ["git", "npm", "npx", "pnpm", "yarn", "cargo", "pip", "python", "node", "cd", "docker", "curl", "winget", "make", "dotnet", "go", "sudo"];

fn shell_lines(text: &str) -> Vec<&str> {
    text.lines().map(|l| l.trim().strip_prefix("$ ").unwrap_or(l.trim())).filter(|l| !l.is_empty()).collect()
}

fn runnable(lang: &str, text: &str) -> bool {
    let lines = shell_lines(text);
    !lines.is_empty() && if lang.is_empty() { text.trim_start().starts_with("$ ") || lines[0].split_whitespace().next().is_some_and(|w| COMMANDS.contains(&w)) } else { SHELLS.iter().any(|s| lang.eq_ignore_ascii_case(s)) }
}

pub fn shell_input(text: &str) -> String {
    shell_lines(text).join("\n")
}

const OPTIONS: Options = Options::ENABLE_TABLES.union(Options::ENABLE_STRIKETHROUGH).union(Options::ENABLE_TASKLISTS).union(Options::ENABLE_MATH);

pub fn harmless(text: &str) -> String {
    let mut text = text.to_string();
    for _ in 0..8 {
        let mut cuts: Vec<std::ops::Range<usize>> = Vec::new();
        for (event, at) in Parser::new_ext(&text, OPTIONS).into_offset_iter() {
            match event {
                Event::Start(Tag::Image { .. }) => cuts.push(at.start..at.start + 1),
                Event::Start(Tag::HtmlBlock) | Event::InlineHtml(_) => {
                    let mut from = at.start;
                    while let Some(i) = text[from..at.end.max(from)].find("<!--").map(|i| from + i) {
                        from = text[i..].find("-->").map_or(text.len(), |e| i + e + 3);
                        cuts.push(i..from);
                    }
                }
                _ => {}
            }
        }
        if cuts.is_empty() {
            break;
        }
        cuts.sort_by_key(|c| c.start);
        let (mut out, mut at) = (String::new(), 0);
        for c in cuts.into_iter().filter(|c| !c.is_empty()) {
            if c.start >= at {
                out.push_str(&text[at..c.start]);
                at = c.end;
            }
        }
        text = out + &text[at..];
    }
    let shows = parse_links(&text).0.iter().any(|p| matches!(p, Piece::Image { src, .. } if !media::video(src)));
    if shows { text.replace("![", "[") } else { text }
}

/// The pieces of a message and the addresses its links point at.
pub fn parse_links(src: &str) -> (Vec<Piece>, Vec<String>) {
    let src = math_delimiters(src);
    let mut b = Builder::default();
    let mut style = Style::default();
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut code: Option<(String, String)> = None;
    let mut image: Option<(String, String)> = None;
    let (mut quotes, mut listed) = (0, 0);
    for (event, at) in Parser::new_ext(&src, OPTIONS).into_offset_iter() {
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
            Event::Text(t) => match (&mut code, &mut image) {
                (Some(c), _) => c.1.push_str(&t),
                (_, Some(i)) => i.1.push_str(&t),
                _ => b.push(&t, style),
            },
            Event::Html(t) | Event::InlineHtml(t) => b.push(&t, style),
            Event::Code(t) => b.push(&t, Style { code: true, ..style }),
            Event::InlineMath(t) | Event::DisplayMath(t) if b.table.is_some() => b.push(&latex(&t), Style { italic: true, ..style }),
            Event::InlineMath(t) if math::inline(&t, &src[at.end..]) => b.push(&t, Style { math: true, ..style }),
            Event::InlineMath(t) => b.push(&format!("${t}$"), style),
            Event::DisplayMath(t) => {
                b.flush();
                b.out.push(Piece::Math(t.into_string()));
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
                Tag::Image { dest_url, .. } if b.table.is_none() => image = Some((dest_url.to_string(), String::new())),
                Tag::Strong => style.bold = true,
                Tag::Emphasis => style.italic = true,
                Tag::Strikethrough if b.table.is_some() => b.push("~~", style),
                Tag::Strikethrough => style.strike = true,
                Tag::BlockQuote(_) => (quotes, style.italic) = (quotes + 1, true),
                Tag::Paragraph if quotes > 0 && (listed < quotes || b.runs.is_empty() || b.pending > 0) => b.push("▎ ", style),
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
                    listed = quotes;
                    b.push(&format!("{}{depth}{mark}", if quotes > 0 { "▎ " } else { "" }), style);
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
                TagEnd::Link => {
                    let video = b.table.is_none().then(|| b.links.get(usize::from(style.link).wrapping_sub(1))).flatten().filter(|l| media::video(l)).cloned();
                    style.link = 0;
                    if let Some(src) = video {
                        b.flush();
                        b.out.push(Piece::Image { alt: String::new(), src });
                    }
                }
                // shortcut: an image inside a line of text becomes its own block, lay it out inline if messages mix them
                TagEnd::Image => {
                    if let Some((src, alt)) = image.take() {
                        b.flush();
                        b.out.push(Piece::Image { alt, src });
                    }
                }
                TagEnd::Strong => style.bold = style.level > 0,
                TagEnd::Emphasis => style.italic = quotes > 0,
                TagEnd::Strikethrough if b.table.is_some() => b.push("~~", style),
                TagEnd::Strikethrough => style.strike = false,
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
        Piece::Text(runs) => runs.into_iter().filter(|r| r.1.level != GAP).map(|r| if r.1.math { latex(&r.0) } else { r.0 }).collect(),
        Piece::Code { text, .. } => text,
        Piece::Table(rows) => rows.iter().map(|r| r.join("  ")).collect::<Vec<_>>().join("\n"),
        Piece::Image { alt, .. } => alt,
        Piece::Math(tex) => latex(&tex),
    });
    lines.collect::<Vec<String>>().join("\n")
}

fn wrap(arg: &str) -> String {
    if arg.chars().count() <= 1 || arg.chars().all(|c| c.is_alphanumeric() || c == '.') { arg.into() } else { format!("({arg})") }
}

fn mapped(arg: &str, (from, to): (&str, &str)) -> Option<String> {
    arg.chars().map(|c| from.chars().position(|f| f == c).and_then(|i| to.chars().nth(i))).collect()
}

const DEEPEST: usize = 100;

fn command(c: &[char], i: &mut usize, deep: usize) -> String {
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
            let (a, b) = (atom(c, i, deep + 1), atom(c, i, deep + 1));
            format!("{}/{}", wrap(&a), wrap(&b))
        }
        "sqrt" => {
            if c.get(*i) == Some(&'[') {
                *i += c[*i..].iter().position(|ch| *ch == ']').map_or(0, |n| n + 1);
            }
            format!("√{}", wrap(&atom(c, i, deep + 1)))
        }
        "text" | "mathrm" | "mathbf" | "mathit" | "mathcal" | "mathsf" | "mathtt" | "textbf" | "textit" | "operatorname" | "boldsymbol" => atom(c, i, deep + 1),
        "mathbb" => {
            let arg = atom(c, i, deep + 1);
            mapped(&arg, BLACKBOARD).unwrap_or(arg)
        }
        "begin" | "end" => {
            atom(c, i, deep + 1);
            String::new()
        }
        "left" | "right" | "big" | "Big" | "bigg" | "Bigg" | "displaystyle" | "limits" | "nolimits" => String::new(),
        "quad" | "qquad" => "  ".into(),
        _ => SYMBOLS.iter().find(|s| s.0 == name).map_or(name.clone(), |s| s.1.into()),
    }
}

fn atom(c: &[char], i: &mut usize, deep: usize) -> String {
    while c.get(*i) == Some(&' ') {
        *i += 1;
    }
    if deep > DEEPEST {
        *i = c.len();
        return "…".into();
    }
    *i += 1;
    match c.get(*i - 1) {
        Some('{') => group(c, i, deep + 1, true),
        Some('\\') => command(c, i, deep + 1),
        Some(ch) => ch.to_string(),
        None => String::new(),
    }
}

fn group(c: &[char], i: &mut usize, deep: usize, braced: bool) -> String {
    let mut out = String::new();
    if deep > DEEPEST {
        *i = c.len();
        return "…".into();
    }
    while let Some(&ch) = c.get(*i) {
        *i += 1;
        match ch {
            '}' if braced => break,
            '{' => out.push_str(&group(c, i, deep + 1, true)),
            '^' | '_' => {
                let arg = atom(c, i, deep + 1);
                match mapped(&arg, if ch == '^' { SUPER } else { SUB }) {
                    Some(script) => out.push_str(&script),
                    None if arg.chars().count() > 1 => out.push_str(&format!("{ch}({arg})")),
                    None => out.extend([ch.to_string(), arg]),
                }
            }
            '\\' => out.push_str(&command(c, i, deep + 1)),
            '&' => out.push_str("  "),
            '~' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
}

// shortcut: maths in a table cell, in a preview or still being typeset reads as one line of Unicode (fractions as a/b)
pub fn latex(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let lines: Vec<String> = group(&chars, &mut 0, 0, false).lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    lines.join("\n").trim().to_string()
}

fn diagram_id(lang: &str, text: &str) -> Option<u64> {
    diagram::is_mermaid(lang).then(|| {
        let mut hasher = super::hasher();
        text.hash(&mut hasher);
        hasher.finish()
    })
}

impl Ui {
    pub(super) fn doc(&mut self, text: &str) -> (TextKey, Rc<(Vec<Piece>, Vec<String>)>) {
        let mut hasher = super::hasher();
        (text, &self.folder).hash(&mut hasher);
        let key = hasher.finish();
        if !self.docs.contains_key(&key) {
            let mut doc = parse_links(text);
            if let Some(folder) = self.folder.clone() {
                link_files(&mut doc, |r| self.resolve(&folder, r));
            }
            self.docs.insert(key, (Rc::new(doc), true));
        }
        let d = self.docs.get_mut(&key).expect("inserted above");
        d.1 = true;
        (key, d.0.clone())
    }

    // a streamed message is parsed again on each change, so a path is looked up on disk at most every two seconds
    fn resolve(&mut self, folder: &Path, word: &str) -> Option<String> {
        let (path, line, column) = file_ref(word)?;
        let full = folder.join(path.trim_start_matches("./").replace('/', std::path::MAIN_SEPARATOR_STR));
        let fresh = self.files.get(&full).filter(|f| self.time - f.1 < 2.0).map(|f| f.0);
        let found = fresh.unwrap_or_else(|| {
            let found = full.is_file();
            self.files.insert(full.clone(), (found, self.time));
            found
        });
        found.then(|| format!("{LOCAL}{}:{line}:{column}", full.display()))
    }

    /// Each math run is one invisible `SLOT` as wide as its picture in `maths`, tagged with its place, and a line tall enough for it.
    fn rich(&mut self, seed: (TextKey, usize), runs: &[(String, Style)], maths: &[media::Tex], size: f32, wrap: f32) -> (TextKey, Vec2) {
        let mut hasher = super::hasher();
        (seed, (size * 16.0) as u32, privacy::stamp()).hash(&mut hasher);
        maths.iter().for_each(|t| t.key.hash(&mut hasher));
        let slot = if maths.is_empty() { 0.0 } else { self.measure(SLOT, size, Font::Text) / size };
        let line = (size * PROSE).round();
        self.shaped(hasher.finish(), wrap, line, |fonts| {
            let mut buffer = Buffer::new(fonts, Metrics::new(size, line));
            let mut n = 0;
            let said: Vec<_> = runs.iter().map(|(t, s)| (privacy::read(t), s)).collect();
            let spans = said.iter().map(|(t, s)| {
                let a = s.attrs(size);
                let Some(tex) = maths.get(n).filter(|_| s.math) else { return (&**t, a) };
                n += 1;
                let (z, pad) = (s.size(size), tex.meta[1]);
                let (up, down) = (tex.meta[0] - pad, tex.h as f32 - tex.meta[0] - pad);
                // the baseline sits about 0.4 em below a line's middle, so the line grows only as far as the maths reaches past it
                let tall = (if s.level > 0 { (z * LINE).round() } else { line }).max(2.0 * up - 0.8 * z).max(2.0 * down + 0.8 * z).ceil();
                let a = a.color(Color::rgba(0, 0, 0, 0)).metadata(n).letter_spacing((tex.w as f32 - pad * 2.0) / z - slot).metrics(Metrics::new(z, tall));
                (&**t, a)
            });
            buffer.set_rich_text(spans, &attrs(Font::Text), Shaping::Advanced, None);
            buffer
        })
    }

    fn code(&mut self, text: &str, lang: &str, size: f32, wrap: f32) -> (TextKey, Vec2) {
        // glyph colours do not fade with the card, so a fading card draws its code plain
        if self.alpha < 0.99 {
            return self.cached_read(text, size, Font::Mono, wrap);
        }
        let text = &*privacy::read(text);
        let (light, line) = (self.lit(), (size * LINE).round());
        self.shaped(super::hash_of((text, lang, (size * 16.0) as u32, "code", light)), wrap, line, |fonts| {
            let mut buffer = Buffer::new(fonts, Metrics::new(size, line));
            let mut at = 0;
            let runs = syntax::spans(text, lang).into_iter().map(|(end, tone)| {
                let run = &text[std::mem::replace(&mut at, end)..end];
                (run, tone.color().map(|c| if light { super::tint::text(c) } else { c }).map_or(attrs(Font::Mono), |c| attrs(Font::Mono).color(Color::rgba(c[0], c[1], c[2], c[3]))))
            });
            buffer.set_rich_text(runs, &attrs(Font::Mono), Shaping::Advanced, None);
            buffer
        })
    }

    /// One line of code in the colours of `lang`, a fence label or a file extension.
    pub fn code_in(&mut self, text: &str, lang: &str, row: Rect, size: f32, color: [u8; 4], clip: Rect) {
        let key = self.code(text, lang, size, 0.0).0;
        let color = self.faded(color);
        self.push_text(Src::Label(key), Vec2::new(row.x, row.y + (row.h - (size * LINE).round()) * 0.5), clip, color);
    }

    fn underline(&mut self, key: TextKey, pos: Vec2, clip: Rect, mark: usize, tone: [f32; 4]) {
        let marked = |m: usize| m == mark || m == BOTH;
        let (drop, thick) = (self.px(2.0), self.px(1.0).max(1.0));
        let lines: Vec<Rect> = self.cache[&key]
            .buffer
            .layout_runs()
            .flat_map(|r| r.glyphs.chunk_by(|a, b| marked(a.metadata) == marked(b.metadata)).filter(|g| marked(g[0].metadata)).map(move |g| (g, r.line_y)))
            .map(|(g, base)| {
                let last = &g[g.len() - 1];
                let drop = if mark == STRIKE { -0.3 * last.font_size } else { drop };
                Rect::new(pos.x + g[0].x, (pos.y + base + drop).round(), last.x + last.w - g[0].x, thick).intersect(&clip)
            })
            .filter(|r| r.w > 0.0 && r.h > 0.0)
            .collect();
        for line in lines {
            self.fill(line, 0.0, tone);
        }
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

    // counted once per text and query: the find bar asks for every message each frame
    pub fn occurrences(&mut self, text: &str, rich: bool) -> usize {
        if self.found.0 != self.find {
            self.found = (self.find.clone(), Default::default());
        }
        let mut hasher = super::hasher();
        (text, rich).hash(&mut hasher);
        let key = hasher.finish();
        if let Some(&n) = self.found.1.get(&key) {
            return n;
        }
        let query = self.find.clone();
        let lines = |t: &str| t.lines().map(|l| super::find_spans(l, &query).len()).sum::<usize>();
        let n = if !rich {
            lines(text)
        } else {
            self.doc(text).1 .0.iter().map(|p| match p {
                Piece::Text(runs) => lines(&runs.iter().map(|r| r.0.as_str()).collect::<String>()),
                Piece::Code { lang, text } if diagram_id(lang, text).is_none_or(|id| self.sources.contains(&id)) => lines(text),
                Piece::Table(rows) => rows.iter().flatten().map(|c| lines(c)).sum(),
                Piece::Code { .. } | Piece::Image { .. } | Piece::Math(_) => 0,
            }).sum()
        };
        self.found.1.insert(key, n);
        n
    }

    pub fn markdown_height(&mut self, text: &str, size: f32, wrap: f32) -> f32 {
        self.tall(text, size, wrap, true, true)
    }

    /// A message drawn from its Markdown: styled, selectable text and code blocks with a copy button.
    pub fn markdown(&mut self, text: &str, pos: Vec2, size: f32, color: [u8; 4], wrap: f32, clip: Rect) -> f32 {
        self.lay(text, pos, size, color, wrap, Some(clip)).0
    }

    pub(super) fn typeset<'a>(&mut self, runs: &'a [(String, Style)], size: f32) -> (Cow<'a, [(String, Style)]>, Vec<media::Tex>) {
        let mut maths = Vec::new();
        if !runs.iter().any(|r| r.1.math) {
            return (runs.into(), maths);
        }
        let shown = runs.iter().map(|(t, s)| match s.math.then(|| self.math(t, false, s.size(size))) {
            None => (t.clone(), *s),
            Some(media::Look::Ready(tex)) => {
                maths.push(tex);
                (SLOT.into(), *s)
            }
            Some(media::Look::Pending) => (latex(t), Style { italic: true, math: false, ..*s }),
            Some(media::Look::Failed) => (format!("${t}$"), Style { math: false, ..*s }),
        });
        (shown.collect::<Vec<_>>().into(), maths)
    }

    fn spot_at(&mut self, piece: usize, part: usize, cell: bool) {
        self.spot.iter_mut().for_each(|s| (s.piece, s.part, s.cell) = (piece, part, cell));
    }

    // shortcut: wrapped list lines start at the margin and a table wider than the message keeps its narrow columns whole and cuts the wide ones to one line ending in …, give those their own layout if it reads badly
    pub(super) fn lay(&mut self, text: &str, pos: Vec2, size: f32, color: [u8; 4], wrap: f32, draw: Option<Rect>) -> (f32, Vec<TextKey>, Option<TextKey>) {
        let (doc_key, doc) = self.doc(text);
        let alpha = self.alpha;
        if draw.is_none() {
            self.alpha = 1.0;
        }
        let mut keys = Vec::new();
        let (small, pad, head, gap) = (self.px(12.0), self.px(S12), self.px(ROW_LIST), self.px(S8));
        let mut y = pos.y;
        for (i, piece) in doc.0.iter().enumerate() {
            y += if i > 0 { gap } else { 0.0 };
            self.spot_at(i, 0, false);
            match piece {
                Piece::Text(runs) => {
                    for (n, runs) in paragraphs(runs).iter().enumerate() {
                        self.spot_at(i, n, false);
                        let (runs, maths) = self.typeset(runs, size);
                        let mut hasher = super::hasher();
                        runs.hash(&mut hasher);
                        let (key, extent) = self.rich((hasher.finish(), 0), &runs, &maths, size, wrap);
                        keys.push(key);
                        if let Some(clip) = draw {
                            let over = self.link_at(key, Vec2::new(pos.x, y), &runs).map(|(n, at)| (&doc.1[n as usize - 1], at.intersect(&clip))).filter(|l| l.1.h > 0.0);
                            if let Some((url, at)) = over {
                                let file = url.strip_prefix(LOCAL).and_then(file_ref);
                                let opens = file.is_some() || (url.starts_with("https://") || url.starts_with("http://")) && !url.contains(|c: char| c.is_whitespace() || c.is_control());
                                let said = match file {
                                    Some((path, line, _)) => {
                                        let near = self.folder.as_deref().and_then(|f| Path::new(path).strip_prefix(f).ok());
                                        let near = near.map_or(path.into(), |p| p.display().to_string());
                                        match (cfg!(windows), line) {
                                            (false, _) => super::editor::open_hint(&near, line),
                                            (true, 0) => format!("Open {near} in the preview"),
                                            (true, _) => format!("Open {near} at line {line} in the preview"),
                                        }
                                    }
                                    None if opens && self.inside && !self.input.mods.control_key() && crate::preview::takes(url) => format!("Open in the preview, Ctrl+click for your browser: {url}"),
                                    None if opens => format!("Open in your browser: {url}"),
                                    None => url.clone(),
                                };
                                self.hint(at, &said);
                                self.describe(format!("link:{key}"), accesskit::Role::Link, if file.is_some() { said } else { url.clone() }, at);
                                if opens && self.clicked(at) {
                                    self.link = Some(url.clone());
                                }
                            }
                            self.underline(key, Vec2::new(pos.x, y), clip, LINK, super::LINK_LINE);
                            self.underline(key, Vec2::new(pos.x, y), clip, STRIKE, ink(color));
                            let real = privacy::on().then(|| runs.iter().map(|r| r.0.as_str()).collect::<String>());
                            self.select(key, extent, Vec2::new(pos.x, y), color, clip, real.as_deref());
                            let slots: Vec<(usize, f32, f32)> = self.cache[&key].buffer.layout_runs().flat_map(|r| r.glyphs.iter().filter(|g| (1..BOTH).contains(&g.metadata)).map(move |g| (g.metadata - 1, g.x, r.line_y))).collect();
                            for (n, x, base) in slots {
                                let tex = maths[n];
                                let at = Rect::new((pos.x + x - tex.meta[1]).round(), (y + base - tex.meta[0]).round(), tex.w as f32, tex.h as f32);
                                self.texture(&tex, at, clip, ink(color), 0.0);
                            }
                        }
                        y += extent.y;
                    }
                }
                Piece::Math(tex) => match self.math(tex, true, size) {
                    media::Look::Ready(t) => {
                        let fit = (wrap / t.w as f32).min(1.0);
                        let (w, h) = ((t.w as f32 * fit).round(), (t.h as f32 * fit).round());
                        let at = Rect::new((pos.x + (wrap - w) * 0.5).round(), y, w, h);
                        y += h;
                        let Some(clip) = draw else { continue };
                        self.texture(&t, at, clip, ink(color), 0.0);
                        self.describe(format!("math:{}", t.key), accesskit::Role::Math, tex.clone(), at.intersect(&clip));
                    }
                    look => {
                        let text = if look == media::Look::Pending { latex(tex) } else { format!("$${tex}$$") };
                        let (key, extent) = self.cached_read(&text, size, Font::Text, wrap);
                        keys.push(key);
                        if let Some(clip) = draw {
                            self.select(key, extent, Vec2::new(pos.x, y), color, clip, Some(&text));
                        }
                        y += extent.y;
                    }
                },
                Piece::Code { lang, text } => {
                    let (key, extent) = self.code(text, lang, small, wrap - pad * 2.0);
                    keys.push(key);
                    let mermaid = diagram_id(lang, text);
                    // a block shown as a diagram has no text to mark, so find skips it until it is switched to its source
                    let pictured = mermaid.is_some_and(|id| !self.sources.contains(&id));
                    let picture = match mermaid.filter(|id| !self.sources.contains(id)).map(|_| self.diagram(text, wrap - pad * 2.0)) {
                        Some(media::Look::Ready(tex)) => Some(tex),
                        _ => None,
                    };
                    let fit = picture.map_or(1.0, |t| ((wrap - pad * 2.0) / t.w as f32).min(1.0));
                    let extent = picture.map_or(extent, |t| Vec2::new((t.w as f32 * fit).round(), (t.h as f32 * fit).round()));
                    let card = Rect::new(pos.x, y, wrap, head + extent.y + pad);
                    y = self.run_at(i, card, draw);
                    let Some(clip) = draw.filter(|clip| card.overlaps(clip)) else {
                        if draw.is_some() && !self.find.is_empty() && !pictured {
                            let n = text.lines().map(|l| super::find_spans(l, &self.find).len()).sum::<usize>();
                            if self.find_now.is_some_and(|k| (self.find_seen..self.find_seen + n).contains(&k)) {
                                self.find_at.get_or_insert(card.y + head);
                            }
                            self.find_seen += n;
                        }
                        continue;
                    };
                    self.fill(card.intersect(&clip), self.px(ROUND), super::BUBBLE);
                    self.text_in(lang, Rect::new(card.x + pad, card.y, card.w, head), self.px(11.0), DIM, Font::Text, Some(clip));
                    let top = (card.y + self.px(3.0)).max(clip.y + self.px(3.0)).min(card.y + card.h - head + self.px(3.0));
                    let copy = Rect::new(card.x + card.w - self.px(30.0), top, self.px(26.0), head - self.px(6.0));
                    if copy.within(&clip) {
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
                        let swap = Rect { x: copy.x - copy.w - self.px(4.0), ..copy };
                        if self.runnable && runnable(lang, text) {
                            if self.button(swap) {
                                self.run = Some(super::run_box::Ask { place: self.place, piece: i, script: shell_input(text), card });
                            }
                            self.hint(swap, "Run it here");
                            self.describe(format!("run:{key}"), accesskit::Role::Button, "Run it here", swap);
                            let tone = if self.hovered(swap) { TEXT } else { DIM };
                            let w = self.measure(RUN, small, Font::Icon);
                            self.text_in(RUN, Rect { x: (swap.x + (swap.w - w) * 0.5).round(), ..swap }, small, tone, Font::Icon, Some(clip));
                        }
                        if let Some(id) = mermaid.filter(|id| picture.is_some() || self.sources.contains(id)) {
                            let source = self.sources.contains(&id);
                            let label = if source { "Show the diagram" } else { "Show the source" };
                            if self.button(swap) {
                                if !self.sources.remove(&id) {
                                    self.sources.insert(id);
                                }
                                self.found.1.clear();
                            }
                            self.hint(swap, label);
                            self.describe(format!("diagram:{id}"), accesskit::Role::Button, label, swap);
                            let tone = if self.hovered(swap) { TEXT } else { DIM };
                            self.morph(&format!("diagram:{id}"), (SOURCE, tone), (PICTURE, tone), source, swap, small);
                        }
                    }
                    match picture {
                        Some(tex) => self.texture(&tex, Rect::new(card.x + pad, card.y + head, extent.x, extent.y), clip, [1.0; 4], 0.0),
                        None => {
                            let find = pictured.then(|| std::mem::take(&mut self.find));
                            self.select(key, extent, Vec2::new(card.x + pad, card.y + head), color, clip, Some(text));
                            if let Some(find) = find {
                                self.find = find;
                            }
                        }
                    }
                }
                Piece::Table(rows) => {
                    let (row_h, space) = ((size * PROSE).round(), self.px(S16));
                    let font = |r: usize| if r == 0 { Font::Label } else { Font::Text };
                    let mut widths: Vec<f32> = Vec::new();
                    for (r, row) in rows.iter().enumerate() {
                        widths.resize(widths.len().max(row.len()), 0.0);
                        for (c, cell) in row.iter().enumerate() {
                            let (key, extent) = self.cached_read(cell, size, font(r), 0.0);
                            keys.push(key);
                            widths[c] = widths[c].max(extent.x.ceil());
                        }
                    }
                    let gaps = space * widths.len().saturating_sub(1) as f32;
                    let mut order: Vec<usize> = (0..widths.len()).collect();
                    order.sort_by(|&a, &b| widths[a].total_cmp(&widths[b]));
                    let mut left = (wrap - gaps).max(0.0);
                    for (n, &c) in order.iter().enumerate() {
                        widths[c] = widths[c].min((left / (order.len() - n) as f32).floor());
                        left -= widths[c];
                    }
                    let tops: Vec<f32> = rows.iter().enumerate().scan(y, |t, (r, _)| Some(std::mem::replace(t, *t + row_h + if r == 0 { self.px(7.0) } else { 0.0 }))).collect();
                    let lefts: Vec<f32> = widths.iter().scan(pos.x, |x, w| Some(std::mem::replace(x, *x + w + space))).collect();
                    let picked = draw.filter(|_| self.spot.is_none()).and_then(|clip| self.table_select(&format!("table:{doc_key}:{i}"), rows, &tops, &lefts, Rect::new(pos.x, y, wrap, tops.last().map_or(0.0, |t| t + row_h) - y).intersect(&clip), space));
                    for (r, row) in rows.iter().enumerate() {
                        if let Some(clip) = draw {
                            let mut x = pos.x;
                            for (c, cell) in row.iter().enumerate() {
                                let w = widths[c];
                                let (key, extent) = self.cached_read(cell, size, font(r), 0.0);
                                let at = Vec2::new(x, y + ((row_h - extent.y) * 0.5).round());
                                let tone = if r == 0 { DIM } else { color };
                                let whole = Rect::new(x, y, w, row_h).intersect(&clip);
                                let cut = extent.x > w + 1.0;
                                if picked.is_some_and(|(a, b)| (a..=b).contains(&(r, c))) {
                                    self.fill(Rect::new(x - space * 0.5, y, w + space, row_h).intersect(&clip), 0.0, super::MARKED);
                                }
                                let shown = if cut {
                                    let room = w - self.measure(ELLIPSIS, size, font(r));
                                    let glyphs = self.cache[&key].buffer.layout_runs().flat_map(|l| l.glyphs.iter().map(move |g| (g.x + g.w, l.text[g.start..g.end].trim().is_empty())));
                                    glyphs.take_while(|g| g.0 <= room).filter(|g| !g.1).last().map_or(0.0, |g| g.0)
                                } else {
                                    w
                                };
                                self.spot_at(i, r * super::quote::COLUMNS + c, true);
                                self.select(key, extent, at, tone, Rect::new(x, y, shown, row_h).intersect(&clip), Some(cell));
                                self.mark_cell(Rect::new(x - space * 0.5, y, w + space, row_h).intersect(&clip));
                                if cut {
                                    self.text(ELLIPSIS, Vec2::new(x + shown, at.y), size, tone, font(r), Some(whole));
                                    self.hint(whole, cell);
                                }
                                x += w + space;
                            }
                        }
                        y += row_h;
                        if r == 0 {
                            let w = (widths.iter().sum::<f32>() + gaps).min(wrap);
                            let hair = draw.map_or(Rect::default(), |clip| Rect::new(pos.x, (y + self.px(3.0)).round(), w, self.px(1.0)).intersect(&clip));
                            if hair.h > 0.0 {
                                self.fill(hair, 0.0, super::BORDER);
                            }
                            y += self.px(7.0);
                        }
                    }
                }
                Piece::Image { alt, src } if media::video(src) => {
                    let (target, look) = self.poster(src);
                    let name = target.rsplit(['/', '\\']).next().unwrap_or_default();
                    let poster = match &look {
                        media::Look::Ready(tex) => Some(*tex),
                        _ => None,
                    };
                    let (w, h) = match poster {
                        Some(tex) => {
                            let (w, h) = (tex.meta[0] * self.scale, tex.meta[1] * self.scale);
                            let fit = (wrap / w).min(self.px(IMAGE_HEIGHT) / h).min(1.0);
                            ((w * fit).round(), (h * fit).round())
                        }
                        None => (wrap.min(self.px(360.0)), self.px(64.0)),
                    };
                    let at = Rect::new(pos.x, y, w, h);
                    y += h;
                    let Some(clip) = draw else { continue };
                    let shown = at.intersect(&clip);
                    let label = if alt.is_empty() { name } else { alt };
                    let disc = self.px(40.0);
                    let icon = Rect::new(if poster.is_some() { at.x + (w - disc) * 0.5 } else { at.x + self.px(S16) }, at.y + (h - disc) * 0.5, disc, disc);
                    match poster {
                        Some(tex) => self.texture(&tex, at, clip, [1.0; 4], self.px(ROUND)),
                        None => {
                            self.fill(shown, self.px(ROUND), super::BUBBLE);
                            let text = Rect::new(icon.x + disc + self.px(12.0), at.y, (at.w - disc - self.px(38.0)).max(1.0), h);
                            self.text_in(label, text, size, TEXT, Font::Text, Some(shown));
                        }
                    }
                    if icon.within(&clip) {
                        self.fill(icon, disc * 0.5, super::veil(super::SCRIM, if self.hovered(shown) { 0.75 } else { 0.55 }));
                        let glyph = self.measure(PLAY, self.px(18.0), Font::Icon);
                        self.text_in(PLAY, Rect { x: (icon.x + (disc - glyph) * 0.5).round(), ..icon }, self.px(18.0), [255; 4], Font::Icon, Some(clip));
                    }
                    self.hint(shown, &format!("Play {label}"));
                    self.describe(format!("video:{target}"), accesskit::Role::Button, format!("Play video {label}"), shown);
                    if self.clicked(shown) {
                        self.link = Some(target);
                    }
                }
                Piece::Image { alt, src } => match self.picture(src) {
                    (target, media::Look::Ready(tex)) => {
                        let (w, h) = (tex.meta[0] * self.scale, tex.meta[1] * self.scale);
                        let fit = (wrap / w).min(self.px(IMAGE_HEIGHT) / h).min(1.0);
                        let at = Rect::new(pos.x, y, (w * fit).round(), (h * fit).round());
                        y += at.h;
                        let Some(clip) = draw else { continue };
                        self.texture(&tex, at, clip, [1.0; 4], self.px(ROUND));
                        let shown = at.intersect(&clip);
                        let name = if alt.is_empty() { target.rsplit(['/', '\\']).next().unwrap_or_default() } else { alt };
                        self.hint(shown, name);
                        self.describe(format!("image:{target}"), accesskit::Role::Image, name, shown);
                        if self.clicked(shown) {
                            self.viewer = Some(media::Viewer::new(vec![target], 0));
                        }
                    }
                    (_, look) => {
                        let text = if alt.is_empty() { src } else { alt };
                        let (key, extent) = self.cached_read(text, size, Font::Text, wrap);
                        keys.push(key);
                        let Some(clip) = draw else {
                            y += extent.y;
                            continue;
                        };
                        if look == media::Look::Pending {
                            self.loading(text, Rect::new(pos.x, y, wrap, (size * LINE).round()), size, DIM, Some(clip));
                        } else {
                            self.select(key, extent, Vec2::new(pos.x, y), DIM, clip, Some(text));
                        }
                        y += extent.y;
                    }
                },
            }
        }
        self.alpha = alpha;
        (y - pos.y, keys, Some(doc_key))
    }

    /// A drag from one table cell into another selects the cells between them in reading order; Ctrl+C copies them as tab-separated rows.
    fn table_select(&mut self, key: &str, rows: &[Vec<String>], tops: &[f32], lefts: &[f32], area: Rect, space: f32) -> Option<((usize, usize), (usize, usize))> {
        let cell = |p: Vec2| (tops.iter().rposition(|t| *t <= p.y).unwrap_or(0), lefts.iter().rposition(|l| *l - space * 0.5 <= p.x).unwrap_or(0));
        if let Some(p) = self.input.cursor {
            if self.input.pressed && area.contains(p) {
                self.grid = Some(super::Grid { key: key.into(), anchor: cell(p), head: cell(p), dragging: true });
            } else if let Some(g) = self.grid.as_mut().filter(|g| g.dragging && g.key == key) {
                g.dragging = self.input.down;
                if g.dragging {
                    g.head = cell(p);
                }
            }
        }
        let (a, b) = self.grid.as_ref().filter(|g| g.key == key && g.anchor != g.head).map(|g| (g.anchor.min(g.head), g.anchor.max(g.head)))?;
        self.selection = None;
        if let Some(i) = self.input.keys.iter().position(|k| *k == super::Key::Shortcut("Ctrl+C".into())) {
            self.input.keys.remove(i);
            let picked = |(r, row): (usize, &Vec<String>)| Some(row.iter().enumerate().filter(|(c, _)| (a..=b).contains(&(r, *c))).map(|(_, t)| t.as_str()).collect::<Vec<_>>()).filter(|c| !c.is_empty()).map(|c| c.join("\t"));
            if let Some(mut board) = input::clipboard() {
                let _ = board.set_text(rows.iter().enumerate().filter_map(picked).collect::<Vec<_>>().join("\n"));
            }
        }
        Some((a, b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(src: &str) -> Vec<String> {
        parse(src).into_iter().map(|p| match p {
            Piece::Text(runs) => runs.into_iter().map(|r| if r.1.math { latex(&r.0) } else { r.0 }).collect(),
            Piece::Code { lang, text } => format!("<{lang}>{text}"),
            Piece::Table(rows) => rows.iter().map(|r| r.join(" | ")).collect::<Vec<_>>().join("\n"),
            Piece::Image { alt, src } => format!("![{alt}]({src})"),
            Piece::Math(tex) => latex(&tex),
        }).collect()
    }

    #[test]
    fn a_web_link_says_where_a_click_opens_it() {
        let tip = |url: &str, inside: bool, ctrl: bool| {
            let mut ui = Ui::new();
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.input.cursor = Some(Vec2::new(10.0, 8.0));
            ui.inside = inside;
            ui.input.mods = if ctrl { winit::keyboard::ModifiersState::CONTROL } else { Default::default() };
            ui.markdown(url, Vec2::ZERO, 13.0, TEXT, 700.0, Rect::new(0.0, 0.0, 700.0, 500.0));
            ui.hint.take().expect("a link has a tooltip").1
        };
        let (site, own) = ("https://example.com/a", "https://claude.ai/code");
        assert_eq!(tip(site, true, false), format!("Open in the preview, Ctrl+click for your browser: {site}"));
        for (url, inside, ctrl) in [(site, true, true), (site, false, false), (own, true, false)] {
            assert_eq!(tip(url, inside, ctrl), format!("Open in your browser: {url}"));
        }
    }

    #[test]
    fn an_image_becomes_its_own_piece_with_its_alt_text() {
        assert_eq!(texts("Before\n\n![A chart](charts/a%20b.png)\n\nafter"), ["Before", "![A chart](charts/a%20b.png)", "after"]);
        assert_eq!(texts("| a |\n|---|\n| ![x](y.png) |"), ["a\nx"], "an image in a table cell keeps its alt text");
        assert_eq!(plain("See ![the chart](c.png)"), "See \nthe chart");
        let folder = std::path::Path::new("C:\\dev\\app");
        assert_eq!(media::locate("charts/a%20b.png", folder), folder.join("charts/a b.png").to_str().unwrap());
        let (url, file) = if cfg!(windows) { ("file:///D:/pics/x.png", "D:/pics/x.png") } else { ("file:///pics/x.png", "/pics/x.png") };
        assert_eq!(media::locate(url, folder), file);
        assert_eq!(media::locate("https://example.com/a%20b.png", folder), "https://example.com/a%20b.png");
    }

    #[test]
    fn only_shell_blocks_can_be_run_and_prompts_are_dropped() {
        assert!(runnable("bash", "ls") && runnable("PowerShell", "dir") && runnable("ps1", "dir") && runnable("", "$ ls") && runnable("", "cargo test"));
        assert!(!runnable("rust", "fn main() {}") && !runnable("", "just some words") && !runnable("bash", "  \n"));
        assert_eq!(shell_input("$ cd app\n\nnpm test\n"), "cd app\nnpm test");
    }

    #[test]
    fn a_video_path_in_a_reply_gets_a_card_after_its_text() {
        let mut doc = parse_links("Saved `out/demo.mp4` and out/demo.mp4, plus src/a.rs\n\nDone");
        link_files(&mut doc, |w| (w.ends_with(".mp4") || w.ends_with(".rs")).then(|| format!("{LOCAL}/work/{w}:0:0")));
        assert_eq!(doc.0.len(), 2, "one card for the video named twice, none for the source file");
        assert_eq!(doc.0[1], Piece::Image { alt: String::new(), src: "/work/out/demo.mp4".into() });
    }

    #[test]
    fn a_link_to_a_video_is_followed_by_its_own_card() {
        let (pieces, links) = parse_links("Watch [the demo](out/demo.mp4) now, or [docs](a.html)");
        assert_eq!(links, ["out/demo.mp4", "a.html"]);
        assert_eq!(pieces.len(), 3, "the text before and the card, then the rest");
        assert_eq!(pieces[1], Piece::Image { alt: String::new(), src: "out/demo.mp4".into() });
        assert_eq!(parse_links("[docs](a.html)").0.len(), 1);
    }

    #[test]
    fn an_image_shows_its_alt_text_until_it_loads_then_the_picture_fitted_to_the_message() {
        let dir = std::env::temp_dir().join(format!("nova-md-image-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::from_pixel(800, 100, image::Rgba([200, 100, 50, 255])).save(dir.join("wide.png")).unwrap();
        let mut ui = Ui::new();
        ui.folder = Some(dir.clone());
        let clip = Rect::new(0.0, 0.0, 800.0, 600.0);
        let src = "![A wide bar](wide.png)\n\n![gone](missing.png)";
        let mut h = 0.0;
        for _ in 0..200 {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            h = ui.markdown(src, Vec2::new(20.0, 20.0), 13.0, TEXT, 400.0, clip);
            let done = ui.textured.len() == 1;
            ui.end();
            if done {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(ui.textured.len(), 1, "the picture is drawn");
        assert!((h - (50.0 + 8.0 + 13.0 * LINE)).abs() < 2.0, "800x100 fits 400 wide, then the missing one's alt text: {h}");
        assert!(ui.access.iter().any(|a| a.label == "A wide bar" && a.role == accesskit::Role::Image));
        assert_eq!(ui.markdown_height(src, 13.0, 400.0), h);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn markdown_becomes_styled_runs_and_code_pieces() {
        let doc = parse("# Title\nSome **bold** and `code`.\n\n- one\n- two\n\n```rust\nfn main() {}\n```\nafter");
        let Piece::Text(runs) = &doc[0] else { panic!("text first") };
        assert_eq!(runs[0], ("Title".into(), Style { bold: true, level: 3, ..Style::default() }));
        assert!(runs.contains(&("bold".into(), Style { bold: true, ..Style::default() })));
        assert!(matches!(&parse("~~gone~~ kept")[0], Piece::Text(r) if r[0] == ("gone".into(), Style { strike: true, ..Style::default() }) && !r[1].1.strike));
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
    fn paths_with_a_line_read_as_file_references_and_times_versions_and_addresses_do_not() {
        assert_eq!(file_ref("src/ui/bar.rs:4012"), Some(("src/ui/bar.rs", 4012, 0)));
        assert_eq!(file_ref(r"src\main.rs:957:5"), Some((r"src\main.rs", 957, 5)));
        assert_eq!(file_ref(r"C:\Users\x\a.rs:10"), Some((r"C:\Users\x\a.rs", 10, 0)));
        assert_eq!(file_ref("src/ui/bar.rs#L12"), Some(("src/ui/bar.rs", 12, 0)));
        assert_eq!(file_ref("./foo.py"), Some(("./foo.py", 0, 0)));
        assert_eq!(file_ref("README.md"), Some(("README.md", 0, 0)));
        for not in ["12:30", "http://x:80", "std::fmt", "1.2.3", "v0.3.10", "C:", "hello", r"\\server\share\a.rs", "..."] {
            assert_eq!(file_ref(not), None, "{not}");
        }
        let text = "See (src/a.rs:3), then `b.rs`. Not 10:30 or e.g. std::io!";
        let found: Vec<&str> = file_refs(text).into_iter().map(|(s, e)| &text[s..e]).collect();
        assert_eq!(found, ["src/a.rs:3", "b.rs", "e.g"]);
    }

    #[test]
    fn only_references_that_resolve_become_links_and_local_markdown_links_resolve_too() {
        let mut doc = parse_links("Edit src/a.rs:3 and gone.rs, see `src/a.rs` or [a](src/a.rs#L9) and https://x.dev/a.rs\n\n```\nsrc/a.rs\n```");
        link_files(&mut doc, |w| w.starts_with("src/a.rs").then(|| format!("{LOCAL}{w}")));
        let Piece::Text(runs) = &doc.0[0] else { panic!("text first") };
        let linked: Vec<(&str, &str)> = runs.iter().filter(|r| r.1.link > 0).map(|r| (r.0.as_str(), doc.1[r.1.link as usize - 1].as_str())).collect();
        assert_eq!(linked, [("src/a.rs:3", "\u{1}src/a.rs:3"), ("src/a.rs", "\u{1}src/a.rs"), ("a", "\u{1}src/a.rs#L9"), ("https://x.dev/a.rs", "https://x.dev/a.rs")]);
        assert!(runs.iter().any(|r| r.0 == "src/a.rs" && r.1.code), "a path in a code span links and stays code");
        assert_eq!(doc.0[1], Piece::Code { lang: String::new(), text: "src/a.rs".into() }, "code blocks are left alone");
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
    fn a_path_to_a_file_in_the_chat_folder_is_a_link_that_hands_over_the_file_and_line() {
        let dir = std::env::temp_dir().join(format!("nova-links-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src").join("a.rs"), "fn a() {}\n").unwrap();
        let mut ui = Ui::new();
        let src = "Look at src/a.rs:2 and src/b.rs:2";
        let draw = |ui: &mut Ui, x: f32, pressed: bool| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.folder = Some(dir.clone());
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(x, 28.0)), pressed);
            ui.markdown(src, Vec2::new(20.0, 20.0), 13.0, TEXT, 400.0, Rect::new(0.0, 0.0, 800.0, 600.0));
            ui.end();
        };
        let (before, path) = (ui.measure("Look at ", 13.0, Font::Text), ui.measure("Look at src/a.rs:2 and ", 13.0, Font::Text));
        draw(&mut ui, 20.0 + before + 10.0, false);
        let label = ui.access.iter().find(|a| a.key.starts_with("link:")).map(|a| a.label.clone()).expect("the path is a link");
        assert!(label.starts_with("Open ") && label.contains("a.rs"), "{label}");
        draw(&mut ui, 20.0 + path + 10.0, true);
        assert!(ui.link.is_none() && !ui.access.iter().any(|a| a.key.starts_with("link:")), "a file that is not there is plain text");
        draw(&mut ui, 20.0 + before + 10.0, true);
        let target = ui.link.take().and_then(|l| l.strip_prefix(LOCAL).map(String::from)).expect("a click hands over the file");
        assert_eq!(file_ref(&target).map(|t| (t.1, Path::new(t.0).is_file())), Some((2, true)));
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_marks_each_match_in_text_code_and_tables_and_the_current_one_brighter() {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        let src = "A bucket and a **Bucket**\n\n```rust\nlet bucket = 1;\n```\n\n| x |\n|---|\n| bucket |";
        ui.find = "bucket".into();
        assert_eq!((ui.occurrences(src, true), ui.occurrences("bucket, bucket", false)), (4, 2));
        let drawn = "```mermaid\nflowchart LR\n  A[bucket] --> B\n```";
        assert_eq!(ui.occurrences(drawn, true), 0, "a diagram has no text to mark");
        ui.sources.insert(diagram_id("mermaid", "flowchart LR\n  A[bucket] --> B").unwrap());
        ui.found.1.clear();
        assert_eq!(ui.occurrences(drawn, true), 1, "its source does");
        let marks = |ui: &Ui| ui.quads.iter().filter(|q| q.color[..3] == super::super::FOUND[..3]).map(|q| (q.rect[1], q.color[3])).collect::<Vec<_>>();
        ui.find_now = Some(2);
        ui.markdown(src, Vec2::new(20.0, 20.0), 13.0, TEXT, 400.0, Rect::new(0.0, 0.0, 800.0, 600.0));
        let all = marks(&ui);
        assert_eq!(all.len(), 4, "{all:?}");
        let bright: Vec<_> = all.iter().filter(|m| m.1 > 0.2).collect();
        assert_eq!(bright.len(), 1, "only the current match is bright");
        assert_eq!(ui.find_at, Some(bright[0].0), "and its place is kept for scrolling");
        assert!(bright[0].0 > all[1].0, "the third match is the one in the code");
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
        for deep in ["{", "\\sqrt", "^{", "\\frac{"] {
            assert!(latex(&deep.repeat(200_000)).chars().count() < 200_000);
        }
        for (from, to) in [SUPER, SUB, BLACKBOARD] {
            assert_eq!(from.chars().count(), to.chars().count());
        }
    }

    #[test]
    fn maths_needs_tight_dollars_and_never_comes_from_code() {
        let maths = |src: &str| -> Vec<String> {
            parse(src).into_iter().flat_map(|p| match p {
                Piece::Text(runs) => runs.into_iter().filter(|r| r.1.math).map(|r| r.0).collect(),
                Piece::Math(tex) => vec![tex],
                _ => Vec::new(),
            }).collect()
        };
        assert_eq!(maths(r"rate $r$ and $\min(c, t)$ here"), ["r", r"\min(c, t)"]);
        assert_eq!(maths("$$a^2$$\n\n\\[ b \\]"), ["a^2", "b"]);
        for text in ["Costs $5 and $10 today", "a $ x $ b", "`$x$`", "$x$5 left", "echo $HOME and $PATH", "```\n$x$\n```"] {
            assert!(maths(text).is_empty(), "{text}");
        }
        assert_eq!(texts("echo $HOME and $PATH"), ["echo $HOME and $PATH"]);
    }

    #[test]
    fn maths_is_typeset_on_the_baseline_without_growing_the_line() {
        let mut ui = Ui::new();
        let clip = Rect::new(0.0, 0.0, 800.0, 600.0);
        let src = "A rate $r\\,\\Delta t$ here\n\n$$x = \\frac{1}{2}$$";
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        let plain = ui.markdown_height("A rate r here", 13.0, 400.0);
        ui.end();
        for _ in 0..200 {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.markdown(src, Vec2::new(20.0, 20.0), 13.0, TEXT, 400.0, clip);
            let done = ui.textured.len() == 2;
            ui.end();
            if done {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(ui.textured.len(), 2, "the inline and the display maths are drawn");
        let quad = |n: usize| ui.quads[ui.textured[n].0 as usize].rect;
        let (inline, display) = (quad(0), quad(1));
        assert!(inline[1] > 20.0 && inline[1] + inline[3] < 20.0 + plain, "inside its line: {inline:?}");
        assert!(display[0] > 20.0 + 100.0 && display[1] > 20.0 + plain, "centred below: {display:?}");
        assert!(ui.access.iter().any(|a| a.role == accesskit::Role::Math && a.label == "x = \\frac{1}{2}"));
        let first = ui.cache.values().find(|c| c.buffer.lines.first().is_some_and(|l| l.text() == "A rate \u{fffc} here")).map(|c| c.size.y);
        assert_eq!(first, Some(plain), "the line keeps its height");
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
    fn a_drag_from_the_first_table_cell_to_the_last_selects_the_whole_table() {
        let src = "| a | b |\n|---|---|\n| c | d |";
        let mut ui = Ui::new();
        let h = ui.markdown_height(src, 13.0, 400.0);
        for (at, pressed) in [(Vec2::new(22.0, 24.0), true), (Vec2::new(380.0, 20.0 + h - 4.0), false)] {
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(at), pressed, true);
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.markdown(src, Vec2::new(20.0, 20.0), 13.0, TEXT, 400.0, Rect::new(0.0, 0.0, 800.0, 600.0));
        }
        let g = ui.grid.as_ref().unwrap();
        assert_eq!((g.anchor, g.head), ((0, 0), (1, 1)));
        assert_eq!(ui.quads.len(), 5, "four highlighted cells and the hairline");
        assert!(ui.selection.is_none(), "the first cell's own text selection gives way");
    }

    #[test]
    fn a_cut_off_table_cell_shows_its_whole_text_on_hover() {
        let long = "a cell with far more words than its column has room for";
        let src = format!("| name | about |\n|---|---|\n| b | {long} |");
        let hint = |wrap: f32| {
            let mut ui = Ui::new();
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            let h = ui.markdown_height(&src, 13.0, wrap);
            ui.input.cursor = Some(Vec2::new(20.0 + wrap * 0.5, 20.0 + h - 8.0));
            ui.markdown(&src, Vec2::new(20.0, 20.0), 13.0, TEXT, wrap, Rect::new(0.0, 0.0, 800.0, 600.0));
            ui.hint.take().map(|h| h.1)
        };
        assert_eq!(hint(200.0).as_deref(), Some(long));
        assert_eq!(hint(700.0), None, "a cell that fits needs no tooltip");
    }

    #[test]
    fn a_wide_table_keeps_its_narrow_column_whole_and_ends_a_cut_cell_with_an_ellipsis() {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        let src = "| Id | Idea |\n|---|---|\n| C1 | a cell with far more words than its column has room for |";
        ui.markdown(src, Vec2::new(20.0, 20.0), 13.0, TEXT, 200.0, Rect::new(0.0, 0.0, 800.0, 600.0));
        let (id, dots) = (ui.measure("C1", 13.0, Font::Text), ui.measure(ELLIPSIS, 13.0, Font::Text));
        assert_eq!(ui.texts.len(), 5, "four cells and one ellipsis");
        assert!(ui.texts.iter().filter(|t| t.pos.x == 20.0).all(|t| t.clip.w >= id), "the first column is as wide as its widest cell");
        let last = ui.texts.iter().max_by(|a, b| a.pos.x.total_cmp(&b.pos.x)).unwrap();
        assert!(last.pos.x + dots <= 220.0, "the ellipsis ends inside the table: {}", last.pos.x);
        let cut = ui.texts.iter().filter(|t| t.pos.x > 20.0).map(|t| t.clip.x + t.clip.w).fold(f32::MAX, f32::min);
        assert!(cut <= last.pos.x && cut > last.pos.x - 13.0, "the cut cell stops at a letter's edge, where the ellipsis starts: {cut}");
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

    #[test]
    fn text_long_out_of_view_is_let_go_and_keeps_its_height() {
        let mut ui = Ui::new();
        let frame = |ui: &mut Ui, clock: f64, near: bool| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.clock = clock;
            let h = ui.tall("**one** message", 13.0, 400.0, true, near);
            ui.end();
            (h, ui.cache.is_empty())
        };
        let (h, _) = frame(&mut ui, 0.0, true);
        assert_eq!(frame(&mut ui, 10.0, false), (h, false), "it stays at hand for a while");
        frame(&mut ui, 50.0, false);
        assert_eq!(frame(&mut ui, 51.0, false), (h, true));
        assert_eq!(frame(&mut ui, 52.0, true).0, h);
    }

    #[test]
    fn a_new_width_wraps_the_shaped_text_again_and_a_hurried_frame_keeps_the_old_height() {
        let long = format!("{}\n\n```rs\nlet a = 1; // {}\n```", "a sentence that wraps when the message is narrow ".repeat(6), "a long comment ".repeat(9));
        let fresh = |wrap: f32| {
            let mut ui = Ui::new();
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.markdown_height(&long, 13.0, wrap)
        };
        let mut ui = Ui::new();
        let at = |ui: &mut Ui, wrap: f32, budget| {
            ui.lay_budget = budget;
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            let h = ui.tall(&long, 13.0, wrap, true, false);
            let shaped = ui.cache.len();
            ui.end();
            (h, shaped, ui.unsettled)
        };
        let (none, all) = (std::time::Duration::ZERO, std::time::Duration::MAX);
        let wide = at(&mut ui, 600.0, all);
        assert_eq!(wide.0, fresh(600.0));
        assert_eq!(at(&mut ui, 200.0, none), (wide.0, wide.1, true), "no time left: the old height stands in");
        assert_eq!(at(&mut ui, 200.0, all), (fresh(200.0), wide.1, false), "the shaped text moved to the new width instead of being shaped twice");
    }

    #[test]
    fn a_long_message_is_shaped_in_parts_at_paragraph_breaks() {
        let para = "A paragraph of prose that goes on for a while. ".repeat(10);
        let short = parse(&format!("{para}\n\n{para}"));
        let Piece::Text(runs) = &short[0] else { panic!("text first") };
        assert_eq!(paragraphs(runs).len(), 1, "a short message stays one piece");
        let long = vec![para.trim_end(); 200].join("\n\n");
        let doc = parse(&long);
        let Piece::Text(runs) = &doc[0] else { panic!("text first") };
        let parts = paragraphs(runs);
        assert!(parts.len() > 10 && parts[1..].iter().all(|p| p[0].1.level == GAP), "each later part opens with the paragraph gap");
        let text = |runs: &[(String, Style)]| runs.iter().map(|r| r.0.as_str()).collect::<String>();
        assert_eq!(parts.iter().map(|p| text(p)).collect::<Vec<_>>().join("\n"), text(runs), "nothing is lost between the parts");
    }

    #[test]
    fn a_long_message_with_maths_is_shaped_in_parts_too() {
        let para = "Energy is $E = mc^2$ and the prose goes on for a while. ".repeat(10);
        let long = (0..200).map(|i| format!("Part {i}: {}", para.trim_end())).collect::<Vec<_>>().join("\n\n");
        let doc = parse(&long);
        let Piece::Text(runs) = &doc[0] else { panic!("text first") };
        let parts = paragraphs(runs);
        let maths: Vec<&str> = parts.iter().flat_map(|p| p.iter()).filter(|r| r.1.math).map(|r| r.0.as_str()).collect();
        assert!(parts.len() > 10 && maths.len() == 2000 && maths.iter().all(|m| *m == "E = mc^2"), "no maths span is cut between parts");
        let mut ui = Ui::new();
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        ui.markdown_height(&long, 13.0, 400.0);
        assert!(ui.cache.len() > 10, "each part is shaped on its own: {}", ui.cache.len());
    }
}
