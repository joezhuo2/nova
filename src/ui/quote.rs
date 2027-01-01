use super::icons::CROSS;
use crate::marks::Mark;
use super::draft::Draft;
use super::markdown::{GAP, LOCAL, Piece, RULE, Style, latex, paragraphs, plain};
use super::{Cursor, DIM, FLOAT, Font, KEY, Key, LINE, MARKED, ROUND, ROW_LIST, Rect, S12, S4, S8, Scroll, Selection, TEXT, TextKey, Ui, anim, hash_of, inspect, veil};
use accesskit::Role;
use glam::Vec2;
use glyphon::Buffer;
use std::borrow::Cow;
use std::collections::HashSet;

pub const COLUMNS: usize = 1 << 12;
const CHIP: f32 = 240.0;
const PEEK: f32 = 4.0;
const TIP_LINES: usize = 20;
const TIP_CHARS: usize = 1200;
const END: usize = usize::MAX;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Spot {
    pub chat: u64,
    pub msg: usize,
    pub piece: usize,
    pub part: usize,
    pub cell: bool,
}

impl Spot {
    fn pushed(self, at: usize) -> Spot {
        Spot { msg: self.msg + usize::from(self.msg >= at), ..self }
    }
}

#[derive(Default)]
pub struct Quoting {
    pub on: bool,
    pub now: bool,
    pub key: String,
    pub picked: Option<String>,
    pub menu: Option<(Vec2, String, String)>,
    pub field: Option<usize>,
    pub tapped: Option<Rect>,
    pub(super) slid: usize,
    pub(super) marks: Vec<Rect>,
    shown: Option<(u64, Rect)>,
}

pub type Part = (bool, String);
type Ends = ((Spot, Cursor), (Spot, Cursor));
type Place = (usize, usize, usize, usize);

impl Selection {
    fn ends(&self) -> Option<Ends> {
        let (a, b) = self.span?;
        let (a, b) = ((a, self.anchor), (b, self.head));
        let at = |e: &(Spot, Cursor)| (e.0, e.1.line, e.1.index);
        (at(&a) != at(&b)).then(|| if at(&a) < at(&b) { (a, b) } else { (b, a) })
    }

    pub(super) fn takes(&self, key: TextKey, at: (i32, i32), spot: Option<Spot>, p: Vec2, pos: Vec2, reach: f32) -> bool {
        match (self.span, spot) {
            (None, None) => self.key == key && self.at == at,
            (Some((a, _)), Some(s)) => a.chat == s.chat && (!self.placed || p.y >= pos.y && (!s.cell || s.part % COLUMNS == 0 || p.x >= pos.x - reach)),
            _ => false,
        }
    }

    pub(super) fn within(&self, key: TextKey, at: (i32, i32), spot: Option<Spot>, buffer: &Buffer) -> Option<(Cursor, Cursor)> {
        let order = |c: Cursor| (c.line, c.index);
        let (a, b) = match spot {
            None if self.span.is_none() && self.key == key && self.at == at => {
                if order(self.anchor) <= order(self.head) { (self.anchor, self.head) } else { (self.head, self.anchor) }
            }
            None => return None,
            Some(here) => {
                let ((from, a), (to, b)) = self.ends().filter(|(a, b)| (a.0..=b.0).contains(&here) && (!here.cell || a.0 == b.0))?;
                let last = buffer.lines.len().saturating_sub(1);
                let end = Cursor::new(last, buffer.lines.last().map_or(0, |l| l.text().len()));
                (if here == from { a } else { Cursor::new(0, 0) }, if here == to { b } else { end })
            }
        };
        (order(a) != order(b)).then_some((a, b))
    }
}

fn slice(text: &str, from: (usize, usize), to: (usize, usize)) -> String {
    let lines = text.split('\n').enumerate().skip(from.0).take_while(|l| l.0 <= to.0);
    lines.map(|(i, l)| l.get(if i == from.0 { from.1.min(l.len()) } else { 0 }..if i == to.0 { to.1.min(l.len()) } else { l.len() }).unwrap_or_default()).collect::<Vec<_>>().join("\n")
}

fn fenced(lang: &str, text: &str) -> String {
    let mut fence = "```".to_string();
    while text.contains(&fence) {
        fence.push('`');
    }
    format!("{fence}{lang}\n{text}\n{fence}")
}

fn opening(body: &str) -> (String, &str) {
    if body.starts_with(RULE) {
        return ("---".into(), &body[RULE.len()..]);
    }
    let mut rest = body.trim_start_matches(' ');
    let mut lead = body[..body.len() - rest.len()].to_string();
    for (mark, source) in [("▎ ", "> "), ("• ", "- "), ("☑ ", "[x] "), ("☐ ", "[ ] ")] {
        let inner = rest.trim_start_matches(' ');
        if let Some(r) = inner.strip_prefix(mark) {
            lead.push_str(&rest[..rest.len() - inner.len()]);
            rest = r;
            lead.push_str(source);
        }
    }
    (lead, rest)
}

fn marked(body: &str, s: Style, links: &[String], quoted: bool) -> String {
    let core = body.trim();
    if core.is_empty() {
        return body.into();
    }
    let (before, after) = (&body[..body.len() - body.trim_start().len()], &body[body.trim_end().len()..]);
    let mut said = core.to_string();
    if s.code {
        said = if core.contains('`') { format!("`` {core} ``") } else { format!("`{core}`") };
    }
    if let Some(url) = links.get(usize::from(s.link).wrapping_sub(1)).filter(|u| !u.starts_with(LOCAL) && *u != core) {
        said = format!("[{said}]({url})");
    }
    let mark = format!("{}{}", if s.bold && s.level == 0 { "**" } else { "" }, if s.italic && !quoted { "*" } else { "" }) + if s.strike { "~~" } else { "" };
    format!("{before}{mark}{said}{}{after}", mark.chars().rev().collect::<String>())
}

fn styled(shown: &[(String, Style)], source: &[(String, Style)], links: &[String], from: (usize, usize), to: (usize, usize), rich: bool) -> String {
    let full: String = shown.iter().map(|r| r.0.as_str()).collect();
    let quoted: Vec<bool> = full.split('\n').map(|l| l.trim_start_matches([' ', '•']).starts_with('▎')).collect();
    let (mut out, mut line, mut column) = (String::new(), 0, 0);
    for ((text, s), (tex, whole)) in shown.iter().zip(source) {
        for (k, part) in text.split('\n').enumerate() {
            if k > 0 {
                (line, column) = (line + 1, 0);
                if line > from.0 && line <= to.0 {
                    out.push('\n');
                }
            }
            let start = column;
            column += part.len();
            if line < from.0 || line > to.0 || s.level == GAP {
                continue;
            }
            let lo = if line == from.0 { from.1.saturating_sub(start).min(part.len()) } else { 0 };
            let hi = if line == to.0 { to.1.saturating_sub(start).min(part.len()) } else { part.len() };
            let Some(body) = part.get(lo..hi).filter(|b| !b.is_empty()) else { continue };
            if whole.math {
                out.push_str(&format!("${tex}$"));
            } else if !rich {
                out.push_str(body);
            } else {
                let (lead, rest) = match body.strip_prefix("▎ ") {
                    _ if start + lo == 0 => opening(body),
                    Some(inner) if lo == 0 => ("> ".into(), inner),
                    _ => (String::new(), body),
                };
                if start + lo == 0 && (1..=3).contains(&s.level) {
                    out.push_str(&"#".repeat(4 - s.level as usize));
                    out.push(' ');
                }
                out.push_str(&lead);
                out.push_str(&marked(rest, *s, links, quoted[line]));
            }
        }
    }
    out
}

fn table(rows: &[Vec<String>], from: usize, to: usize, rich: bool) -> String {
    let mut out: Vec<String> = Vec::new();
    if rich && from / COLUMNS == to / COLUMNS {
        return rows.get(from / COLUMNS).map_or(String::new(), |r| r.iter().skip(from % COLUMNS).take(to - from + 1).cloned().collect::<Vec<_>>().join(" | "));
    }
    for (r, row) in rows.iter().enumerate().filter(|(r, _)| (from / COLUMNS..=to / COLUMNS).contains(r)) {
        let cells = row.iter().enumerate().map(|(c, t)| (from..=to).contains(&(r * COLUMNS + c)).then_some(t.as_str()));
        if !rich {
            out.push(cells.flatten().collect::<Vec<_>>().join("\t"));
            continue;
        }
        out.push(format!("| {} |", cells.map(|t| t.unwrap_or_default().replace('|', "\\|")).collect::<Vec<_>>().join(" | ")));
        if out.len() == 1 {
            out.push(format!("|{}", " --- |".repeat(row.len())));
        }
    }
    out.join("\n")
}

pub fn lead(quotes: &[String], said: &str) -> String {
    let line = |l: &str| if l.trim().is_empty() { ">".to_string() } else { format!("> {l}") };
    let quotes = quotes.iter().map(|q| q.lines().map(line).collect::<Vec<_>>().join("\n"));
    quotes.chain((!said.is_empty()).then(|| said.to_string())).collect::<Vec<_>>().join("\n\n")
}

pub fn split(text: &str) -> (Vec<String>, &str) {
    let (mut quotes, mut rest) = (Vec::new(), text);
    loop {
        let t = rest.trim_start_matches(['\r', '\n']);
        let (mut said, mut at) = (Vec::new(), 0);
        for line in t.split_inclusive('\n') {
            let l = line.trim_end_matches(['\r', '\n']);
            let Some(l) = l.strip_prefix("> ").or((l == ">").then_some("")) else { break };
            said.push(l);
            at += line.len();
        }
        if at == 0 {
            let rest = if quotes.is_empty() { text } else { t };
            return (quotes, rest);
        }
        quotes.push(said.join("\n"));
        rest = &t[at..];
    }
}

pub fn before(said: &str, mut draft: Draft, known: &[Mark]) -> Draft {
    let (said, mut marks) = crate::marks::split(said, known);
    marks.append(&mut draft.marks);
    draft.marks = marks;
    let (mut quotes, rest) = split(&said);
    let typed = if draft.text.trim().is_empty() { "" } else { draft.text.as_str() };
    if rest.trim().is_empty() {
        quotes.extend(draft.quotes);
        return Draft { quotes, ..draft };
    }
    let below = lead(&draft.quotes, typed);
    let text = if below.is_empty() { rest.to_string() } else { format!("{rest}\n\n{below}") };
    Draft { text, quotes, ..draft }
}

pub fn parts(text: &str) -> (Vec<Part>, &str) {
    let mut out = Vec::new();
    let mut left = text;
    loop {
        let (quotes, rest) = split(left);
        out.extend(quotes.into_iter().map(|q| (true, q)));
        let next = rest.match_indices("\n\n>").map(|m| m.0 + 2).find(|&at| matches!(rest.as_bytes().get(at + 1), None | Some(b' ' | b'\n')));
        let Some(at) = next else { return (out, rest) };
        out.push((false, rest[..at].trim_end().to_string()));
        left = &rest[at..];
    }
}

fn tip(quote: &str) -> String {
    let lines: Vec<&str> = quote.lines().take(TIP_LINES).collect();
    let mut said: String = lines.join("\n").replace('\t', "    ").chars().take(TIP_CHARS).collect();
    if said.trim_end().len() < quote.replace('\t', "    ").trim_end().len() {
        said.push('…');
    }
    said
}

fn heights(ui: &mut Ui, quotes: &[Part], id: u64, size: f32, wrap: f32, open: &HashSet<u64>, near: bool) -> Vec<(f32, Option<(u64, f32)>)> {
    let (row, inset, place) = ((size * super::markdown::PROSE).round(), ui.px(S12), ui.place);
    let all = quotes.iter().enumerate().map(|(k, (quote, q))| {
        let id = hash_of(("quote", id, k));
        ui.place = id;
        let peek = row * if *quote { PEEK } else { inspect::PEEK_LINES };
        let full = ui.tall(q, size, if *quote { wrap - inset } else { wrap }, *quote, near);
        let cut = full > peek + row * 1.5;
        let h = if cut { (peek + (full - peek) * ui.collapse(&format!("quote:{id}"), open.contains(&id))).round() } else { full };
        (h, cut.then_some((id, full - h)))
    });
    let all = all.collect();
    ui.place = place;
    all
}

pub fn sent_height(ui: &mut Ui, quotes: &[Part], id: u64, size: f32, wrap: f32, open: &HashSet<u64>, near: bool) -> f32 {
    let (line, gap) = ((size * LINE).round(), ui.px(S8));
    heights(ui, quotes, id, size, wrap, open, near).iter().map(|h| h.0 + h.1.map_or(0.0, |_| line) + gap).sum()
}

pub fn sent_width(ui: &mut Ui, quotes: &[Part], size: f32, wrap: f32) -> f32 {
    let inset = ui.px(S12);
    quotes.iter().map(|(quote, q)| {
        let inset = if *quote { inset } else { 0.0 };
        if *quote && (q.contains("```") || q.contains('|')) { wrap } else { (ui.cached_read(q, size, Font::Text, wrap - inset).1.x + inset).min(wrap) }
    }).fold(0.0, f32::max)
}

pub fn sent(ui: &mut Ui, quotes: &[Part], id: u64, at: Vec2, size: f32, wrap: f32, view: Rect, open: &mut HashSet<u64>) {
    let (line, gap, inset, mut y) = ((size * LINE).round(), ui.px(S8), ui.px(S12), at.y);
    let (place, spot, runnable) = (ui.place, ui.spot.take(), std::mem::replace(&mut ui.runnable, false));
    for (k, (h, cut)) in heights(ui, quotes, id, size, wrap, open, true).into_iter().enumerate() {
        let shown = Rect { y, h, ..view }.intersect(&view);
        let (quote, text) = &quotes[k];
        let inset = if *quote { inset } else { 0.0 };
        if shown.h > 0.0 {
            ui.place = hash_of(("quote", id, k));
            if *quote {
                ui.fill(Rect::new(at.x, y, ui.px(2.0), h).intersect(&view), ui.px(1.0), veil(super::HAIR, 0.3));
                ui.markdown(text, Vec2::new(at.x + inset, y), size, DIM, wrap - inset, shown);
            } else {
                ui.selectable(text, Vec2::new(at.x, y), size, TEXT, Font::Text, wrap, Some(shown));
            }
            ui.soften(Rect { y, h, ..view }, 0.0, cut.map_or(0.0, |c| c.1));
        }
        y += h;
        if let Some((id, _)) = cut {
            inspect::show_more(ui, id, &format!("quote:{id}"), if *quote { "quote" } else { "message" }, Vec2::new(at.x + inset, y), size, view, open);
            y += line;
        }
        y += gap;
    }
    (ui.place, ui.spot, ui.runnable) = (place, spot, runnable);
}

pub fn labels(ui: &mut Ui, quotes: &[String]) -> Vec<(String, f32)> {
    let (small, rest) = (ui.px(12.0), ui.px(S12 + 24.0 + S4));
    let room = ui.px(CHIP) - rest;
    quotes.iter().map(|q| {
        let head: String = plain(&q.chars().take(200).collect::<String>()).split_whitespace().collect::<Vec<_>>().join(" ");
        let label = ui.fit(&format!("“{head}”"), small, Font::Text, room);
        let w = ui.measure(&label, small, Font::Text) + rest;
        (label, w)
    }).collect()
}

pub fn chips(ui: &mut Ui, quotes: &mut Vec<String>, labels: &[(String, f32)], view: Rect, mut x: f32) -> f32 {
    let (small, pad, cross, gap) = (ui.px(12.0), ui.px(S12), ui.px(24.0), ui.px(S8));
    let mut removed = None;
    for (k, (label, w)) in labels.iter().enumerate() {
        let whole = Rect::new(x, view.y, *w, view.h);
        x += w + gap;
        let r = whole.intersect(&view);
        if r.w < 1.0 {
            continue;
        }
        ui.fill(r, ui.px(ROUND), KEY);
        ui.text_in(label, Rect { x: whole.x + pad, ..whole }, small, TEXT, Font::Text, Some(view));
        ui.hint(r, &tip(&quotes[k]));
        ui.describe(format!("quote:{k}"), Role::Label, format!("Quote: {}", quotes[k]), r);
        let b = Rect { x: whole.x + whole.w - cross - ui.px(2.0), w: cross, ..whole }.intersect(&view);
        if b.w < cross * 0.5 {
            continue;
        }
        if ui.button(b) {
            removed = Some(k);
        }
        let cw = ui.measure(CROSS, small, Font::Icon);
        ui.text_in(CROSS, Rect { x: b.x + (b.w - cw) * 0.5, ..b }, small, DIM, Font::Icon, Some(view));
        ui.hint(b, "Remove this quote");
        ui.describe(format!("quote:{k}:remove"), Role::Button, format!("Remove this quote: {label}"), b);
    }
    if let Some(k) = removed {
        quotes.remove(k);
    }
    x
}

pub struct Messages<'a> {
    pub chat: u64,
    pub past: usize,
    pub rows: &'a [(Cow<'a, str>, [u8; 4])],
    pub theirs: &'a dyn Fn(usize) -> Option<bool>,
    pub under: Option<usize>,
    pub size: f32,
    pub view: Rect,
}

impl Messages<'_> {
    fn taken(&self, ui: &mut Ui, ((s, a), (e, b)): Ends, quote: bool) -> String {
        let mut out = Vec::new();
        for i in s.msg.max(self.past)..=e.msg {
            let Some(theirs) = i.checked_sub(self.past).filter(|&k| k < self.rows.len()).and_then(|k| (self.theirs)(k)).filter(|t| *t || !quote) else { continue };
            let from = if i == s.msg { (s.piece, s.part, a.line, a.index) } else { (0, 0, 0, 0) };
            let to = if i == e.msg { (e.piece, e.part, b.line, b.index) } else { (END, END, END, END) };
            let text = &self.rows[i - self.past].0;
            out.push(if theirs { ui.excerpt(text, self.size, from, to, quote) } else { slice(text, (from.2, from.3), (to.2, to.3)) });
        }
        out.retain(|t| !t.trim().is_empty());
        out.join("\n\n").trim_matches('\n').trim_end().to_string()
    }

    fn quotable(&self, ends: &Ends) -> bool {
        (ends.0.0.msg..=ends.1.0.msg).any(|i| i.checked_sub(self.past).filter(|&k| k < self.rows.len()).and_then(|k| (self.theirs)(k)) == Some(true))
    }

    pub fn finish(&self, ui: &mut Ui) {
        let marks = std::mem::take(&mut ui.quoting.marks);
        let held = ui.selection.as_ref().filter(|s| s.span.is_some_and(|x| x.0.chat == self.chat));
        let (ends, dragging) = (held.and_then(Selection::ends), held.is_some_and(|s| s.dragging));
        let field = ui.quoting.field.take();
        if let Some(f) = field.filter(|_| dragging && ui.input.pressed) {
            ui.inputs[f].deselect();
        }
        let elsewhere = field.is_some_and(|f| ui.inputs[f].selected());
        if let Some((ends, i)) = ends.zip(ui.input.keys.iter().position(|k| *k == Key::Shortcut("Ctrl+C".into()))).filter(|_| !elsewhere) {
            let text = self.taken(ui, ends, false);
            if !text.is_empty() {
                ui.input.keys.remove(i);
                Ui::copy(text);
            }
        }
        let ready = ends.filter(|e| ui.quoting.on && !dragging && self.quotable(e));
        if ui.quoting.on && ui.input.secondary && ui.hovered(self.view) {
            let said = match (ends.filter(|e| self.quotable(e)), self.under) {
                (Some(e), _) => Some((self.taken(ui, e, true), self.taken(ui, e, false))),
                (None, Some(i)) if (self.theirs)(i) == Some(true) => Some((self.rows[i].0.trim().to_string(), self.rows[i].0.to_string())),
                _ => None,
            };
            let at = ui.input.cursor.unwrap_or_default();
            ui.quoting.menu = said.filter(|s| !s.0.is_empty()).map(|(quote, copy)| (at, quote, copy));
        }
        let mut pick = ui.quoting.now && ready.is_some();
        ui.quoting.now &= !pick;
        let was = ui.quoting.shown.filter(|s| s.0 == self.chat).map(|s| s.1);
        let spot = ready.and_then(|_| self.spot(ui, &marks));
        let fade = ui.transition(&format!("reply:{}", self.chat), spot.is_some(), anim::FAST);
        match spot.or(was).filter(|_| fade > 0.0) {
            Some(r) => {
                ui.quoting.shown = Some((self.chat, r));
                ui.held.retain(|m| Some(*m) != was);
                let alpha = ui.alpha;
                ui.alpha *= fade;
                ui.occlude(r);
                ui.shadow(r, ui.px(ROUND), ui.alpha);
                ui.fill(r, ui.px(ROUND), FLOAT);
                ui.fill(r, ui.px(ROUND), KEY);
                if spot.is_some() {
                    if ui.button(r) {
                        (pick, ui.quoting.tapped) = (true, Some(r));
                    }
                    ui.open_menus.push(r);
                    let tip = format!("Quote this in your next message ({})", ui.quoting.key);
                    ui.hint(r, &tip);
                    ui.describe("reply", Role::Button, "Reply: quote the selected text in your next message", r);
                }
                let (small, w) = (ui.px(12.0), ui.measure(REPLY, ui.px(12.0), Font::Label));
                ui.text_in(REPLY, Rect { x: (r.x + (r.w - w) * 0.5).round(), ..r }, small, TEXT, Font::Label, None);
                ui.alpha = alpha;
            }
            None if was.is_some() => ui.quoting.shown = None,
            None => {}
        }
        if let Some(e) = ready.filter(|_| pick) {
            ui.quoting.picked = Some(self.taken(ui, e, true)).filter(|q| !q.is_empty());
            ui.selection = None;
        }
    }

    fn spot(&self, ui: &mut Ui, marks: &[Rect]) -> Option<Rect> {
        let last = marks.iter().copied().max_by(|a, b| (a.y + a.h, a.x + a.w).partial_cmp(&(b.y + b.h, b.x + b.w)).unwrap_or(std::cmp::Ordering::Equal))?;
        let top = marks.iter().map(|m| m.y).fold(f32::MAX, f32::min);
        let (gap, h, view) = (ui.px(S4), ui.px(ROW_LIST), self.view);
        let w = ui.measure(REPLY, ui.px(12.0), Font::Label) + ui.px(S12) * 2.0;
        let (below, above, floor, right) = (last.y + last.h + gap, top - gap - h, view.y + view.h, (view.x + view.w - w).max(view.x));
        let x = (last.x + last.w - w).clamp(view.x, right);
        let (after, middle) = (last.x + last.w + ui.px(S8), last.y + (last.h - h) * 0.5);
        let (x, y) = if below + h <= floor {
            (x, below)
        } else if above >= view.y {
            (x, above)
        } else if after <= right {
            (after, middle.min(floor - h))
        } else {
            (right, (floor - h - gap).max(view.y))
        };
        Some(Rect::new(x.round(), y.round(), w.round(), h))
    }
}

const REPLY: &str = "Reply";

impl Ui {
    pub(super) fn pass_double(&mut self) {
        let i = &mut self.input;
        if i.pressed && i.double && i.cursor.zip(self.quoting.tapped).is_some_and(|(p, r)| r.contains(p)) {
            (i.pressed, i.double) = (false, false);
        }
        if i.pressed {
            self.quoting.tapped = None;
        }
    }

    pub(super) fn follow(&mut self, chat: u64, slid: &[usize]) {
        self.quoting.slid = slid.len();
        let Some(s) = self.selection.as_mut().filter(|s| s.span.is_some_and(|x| x.0.chat == chat)) else { return };
        for &at in slid.get(s.slid..).unwrap_or_default() {
            s.span = s.span.map(|(a, b)| (a.pushed(at), b.pushed(at)));
        }
        s.slid = slid.len();
    }

    pub(super) fn mark_cell(&mut self, r: Rect) {
        let covers = |here: Spot| self.selection.as_ref().and_then(Selection::ends).is_some_and(|(a, b)| a.0 != b.0 && (a.0..=b.0).contains(&here));
        if self.spot.is_some_and(covers) && r.w > 0.0 && r.h > 0.0 {
            self.fill(r, 0.0, MARKED);
            self.quoting.marks.push(r);
        }
    }

    pub(super) fn excerpt(&mut self, text: &str, size: f32, from: Place, to: Place, rich: bool) -> String {
        let doc = self.doc(text).1;
        let mut out = Vec::new();
        let alone = (from.0, from.1) == (to.0, to.1);
        for (i, piece) in doc.0.iter().enumerate().skip(from.0).take_while(|p| p.0 <= to.0) {
            let starts = |part: usize| if (i, part) == (from.0, from.1) { (from.2, from.3) } else { (0, 0) };
            let stops = |part: usize| if (i, part) == (to.0, to.1) { (to.2, to.3) } else { (END, END) };
            let parts = (if i == from.0 { from.1 } else { 0 }, if i == to.0 { to.1 } else { END });
            out.push(match piece {
                Piece::Text(runs) => {
                    let mut said = Vec::new();
                    for (n, runs) in paragraphs(runs).iter().enumerate().filter(|(n, _)| (parts.0..=parts.1).contains(n)) {
                        let shown = self.typeset(runs, size).0;
                        said.push(styled(&shown, runs, &doc.1, starts(n), stops(n), rich));
                    }
                    said.join("\n")
                }
                Piece::Code { lang, text } => {
                    let said = slice(text, starts(0), stops(0));
                    if !rich || said.trim().is_empty() || (alone && !said.contains('\n') && said.len() < text.len()) { said } else { fenced(lang, &said) }
                }
                Piece::Table(rows) if alone => rows.get(from.1 / COLUMNS).and_then(|r| r.get(from.1 % COLUMNS)).map_or(String::new(), |t| slice(t, starts(from.1), stops(from.1))),
                Piece::Table(rows) => table(rows, parts.0, parts.1.min(rows.len() * COLUMNS - 1), rich),
                Piece::Math(tex) => if rich { format!("$${tex}$$") } else { latex(tex) },
                Piece::Image { alt, .. } if alt.is_empty() => String::new(),
                Piece::Image { alt, src } => if rich { format!("![{alt}]({src})") } else { alt.clone() },
            });
        }
        out.retain(|t| !t.trim().is_empty());
        out.join("\n\n")
    }

    pub(super) fn sideways(&mut self, s: &mut Scroll, view: Rect, all: f32) -> f32 {
        let over = (all - view.w).max(0.0);
        let wheel = if over > 0.0 && self.hovered(view) { std::mem::take(&mut self.input.scroll) + std::mem::take(&mut self.input.pan) } else { 0.0 };
        s.target = if all > s.content || view.w < s.wide { over } else { super::wheeled(s.pos, s.target, -wheel * self.px(60.0)).clamp(0.0, over) };
        (s.content, s.wide) = (all, view.w);
        super::ease(&mut s.pos, s.target, super::SCROLL_RATE, self.dt);
        s.pos.min(over).round()
    }
}

#[cfg(test)]
thread_local! {
    pub static COPIED: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPLY: &str = "Uses a **token bucket** in `limits.rs`.\n\n- first *item*\n- second\n  1. nested\n\n## Code\n\n```rust\nfn a() {}\nfn b() {}\n```\n\n| Plan | Rate |\n|---|---|\n| Free | 60 |\n| Pro | 600 |\n\n> wise words\n\nSee [docs](https://a.b/c).";
    const ALL: (Place, Place) = ((0, 0, 0, 0), (END, END, END, END));

    #[test]
    fn a_whole_message_comes_back_as_the_markdown_it_was_written_in() {
        let mut ui = Ui::new();
        let want = REPLY.replace("|---|---|", "| --- | --- |");
        assert_eq!(ui.excerpt(REPLY, 13.0, ALL.0, ALL.1, true), want);
        let long = "A paragraph that wraps on a narrow card but is one line. ".repeat(60);
        let long = format!("{}\n\n{}", long.trim(), long.trim());
        assert_eq!(ui.excerpt(&long, 13.0, ALL.0, ALL.1, true), long, "no visual line breaks, paragraphs kept");
    }

    #[test]
    fn a_part_of_a_message_keeps_only_what_was_selected() {
        let mut ui = Ui::new();
        let mut cut = |from: Place, to: Place| ui.excerpt(REPLY, 13.0, from, to, true);
        assert_eq!(cut((0, 0, 0, 5), (0, 0, 0, 12)), "a **token**");
        assert_eq!(cut((1, 0, 0, 3), (1, 0, 0, 6)), "a()", "a word of code stays inline");
        assert_eq!(cut((1, 0, 1, 0), (2, 0, 0, 0)), "```rust\nfn b() {}\n```\n\nPlan", "cells of one row are no table");
        assert_eq!(cut((2, COLUMNS + 1, 0, 0), (2, 2 * COLUMNS + 1, 0, 3)), "|  | 60 |\n| --- | --- |\n| Pro | 600 |");
        assert_eq!(cut((2, 2 * COLUMNS, 0, 0), (2, 2 * COLUMNS, 0, 2)), "Pr", "text inside one cell is plain text");
        assert_eq!(ui.excerpt(REPLY, 13.0, (2, COLUMNS, 0, 0), (2, 2 * COLUMNS + 1, 0, 3), false), "Free\t60\nPro\t600", "a copy is tab-separated");
    }

    #[test]
    fn quotes_lead_the_message_and_are_read_back_from_it() {
        let quotes = vec!["one\n\ntwo".to_string(), "> nested".to_string()];
        let said = lead(&quotes, "why?");
        assert_eq!(said, "> one\n>\n> two\n\n> > nested\n\nwhy?");
        assert_eq!(split(&said), (quotes.clone(), "why?"));
        assert_eq!(split(&lead(&quotes, "")), (quotes, ""), "quotes alone");
        assert_eq!(lead(&[], "plain"), "plain");
        assert_eq!(split("\n>_< hi"), (Vec::new(), "\n>_< hi"), "a face is no quote");
    }

    #[test]
    fn a_list_in_a_quote_keeps_its_bar_and_comes_back_as_it_was_written() {
        let mut ui = Ui::new();
        for text in ["> - one\n> - two", "> before\n\n> - one\n>   - deep\n\nafter", "- > in a list"] {
            let doc = ui.doc(text).1;
            let shown: String = doc.0.iter().filter_map(|p| if let Piece::Text(runs) = p { Some(runs.iter().map(|r| r.0.as_str()).collect::<String>()) } else { None }).collect();
            assert!(shown.lines().filter(|l| !l.trim().is_empty() && *l != "after").all(|l| l.matches('▎').count() == 1), "{text:?}: {shown:?}");
            assert!(!ui.excerpt(text, 13.0, ALL.0, ALL.1, true).contains('*'), "{text:?}");
        }
        assert_eq!(ui.excerpt("> - one\n> - two", 13.0, ALL.0, ALL.1, true), "> - one\n> - two");
        assert_eq!(ui.excerpt("- > in a list", 13.0, ALL.0, ALL.1, true), "- > in a list");
    }

    #[test]
    fn a_message_put_back_keeps_its_place_before_what_is_in_the_box() {
        let draft = |text: &str, quotes: &[&str]| Draft { text: text.into(), quotes: quotes.iter().map(|q| q.to_string()).collect(), ..Draft::default() };
        assert_eq!(before("> q1\n\nfirst", draft("", &[]), &[]), draft("first", &["q1"]));
        assert_eq!(before("> q1\n\nfirst", draft("third", &["q3"]), &[]), draft("first\n\n> q3\n\nthird", &["q1"]));
        assert_eq!(before("> q1", draft("third", &["q3"]), &[]), draft("third", &["q1", "q3"]));
        assert_eq!(before("first", draft("third", &[]), &[]), draft("first\n\nthird", &[]));
    }

    #[test]
    fn a_quote_further_down_a_sent_message_is_a_part_of_its_own() {
        let part = |quote: bool, text: &str| (quote, text.to_string());
        assert_eq!(parts("> q1\n\nfirst\n\n> q2\n>\n> more\n\nsecond"), (vec![part(true, "q1"), part(false, "first"), part(true, "q2\n\nmore")], "second"));
        assert_eq!(parts("run\n> npm test\n\n>_<"), (Vec::new(), "run\n> npm test\n\n>_<"), "only a paragraph of its own is a quote");
        assert_eq!(parts("first\n\n> last"), (vec![part(false, "first"), part(true, "last")], ""));
    }

    #[test]
    fn quotes_text_and_notes_of_one_message_come_back_as_they_went() {
        let quotes = vec!["first one".to_string(), "- a list\n- of two".to_string()];
        let marks = crate::marks::load(&serde_json::json!([{"id": "a", "note": "smaller", "name": "button", "lines": ["Selector: #a"]}, {"id": "b", "note": "> bold", "name": "p", "lines": ["Selector: p"]}]));
        let sent = crate::marks::join(&lead(&quotes, "do these"), &marks, std::path::Path::new("."));
        let at = |s: &str| sent.find(s).unwrap();
        assert!(at("> first one") < at("> - a list") && at("> - a list") < at("do these") && at("do these") < at("Note 1: "));
        let back = before(&sent, Draft::default(), &marks);
        assert_eq!((back.quotes, back.text.as_str()), (quotes, "do these"));
        assert_eq!(back.marks.iter().map(|m| m.note.as_str()).collect::<Vec<_>>(), ["smaller", "> bold"]);
    }

    #[test]
    fn the_newest_chip_stays_in_view_when_the_row_gets_narrower() {
        let (mut ui, mut s) = (Ui::new(), super::super::Scroll::default());
        ui.dt = 1.0;
        let mut rest = |w: f32| (0..60).map(|_| ui.sideways(&mut s, Rect::new(0.0, 0.0, w, 24.0), 300.0)).last();
        assert_eq!((rest(400.0), rest(200.0), rest(400.0)), (Some(0.0), Some(100.0), Some(0.0)));
    }

    #[test]
    fn a_long_quote_has_a_short_tooltip() {
        assert_eq!(tip("a\tb"), "a    b");
        let long = tip(&"line\n".repeat(500));
        assert!(long.lines().count() <= TIP_LINES && long.ends_with('…'));
    }
}
