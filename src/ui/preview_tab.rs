use super::{AMBER, DIM, Font, HOVER, IN_USE, LINE, Rect, SELECTED, TAB, TEXT, Ui, ROUND, ROW_LIST, S12, S24, S8};
use crate::agents::{Agent, Touched};
use crate::preview::{Go, MOST_TABS, NEEDS_WINDOWS, Page, Previews, RUNTIME, address};
use accesskit::Role;
use glam::Vec2;
use winit::keyboard::NamedKey;

const BACK: &str = "\u{E76B}";
const RELOAD: &str = "\u{E72C}";
const OPEN: &str = "\u{E8A7}";
const CLOSE: &str = "\u{E711}";
const ADD: &str = "\u{E710}";
const SHARE: &str = "\u{E890}";
const MARK: &str = "\u{E90A}";

fn strip(ui: &mut Ui, page: &mut Page, row: Rect) {
    let (size, gap, inset) = (ui.px(12.0), ui.px(2.0), ui.px(S8));
    let (shown, shared) = (page.tab().id, page.shared);
    let share = Rect { x: row.x + row.w - row.h, w: row.h, ..row };
    let on = shared == Some(shown);
    if on {
        ui.fill(share, ui.px(ROUND), SELECTED);
    }
    let tab = page.tab();
    let (can, tip) = match (tab.agent, on) {
        (true, _) => (false, "The agent works in this tab"),
        (_, true) => (true, "The agent can read this tab: click to stop sharing"),
        _ => (!tab.url().is_empty(), "Share this tab with the agent: it can read the page, not click or type in it"),
    };
    if icon(ui, share, SHARE, tip, "preview-share", can) {
        page.share();
    }
    let n = page.tabs.len();
    let w = ((share.x - inset - row.h - row.x) / n as f32 - gap).clamp(0.0, ui.px(168.0)).floor();
    let (mut go, mut shut) = (None, None);
    for (i, tab) in page.tabs.iter().enumerate() {
        let r = Rect { x: row.x + i as f32 * (w + gap), w, ..row };
        let (now, name) = (tab.id == shown, tab.name());
        if now || ui.hovered(r) {
            ui.fill(r, ui.px(ROUND), if now { TAB } else { HOVER });
        }
        let mut x = r.x + inset;
        if tab.agent || shared == Some(tab.id) {
            let dot = ui.px(6.0);
            ui.fill(Rect::new(x, (r.y + (r.h - dot) * 0.5).round(), dot, dot), dot * 0.5, IN_USE);
            x += dot + ui.px(6.0);
        }
        let cross = Rect { x: r.x + r.w - ui.px(20.0), w: ui.px(20.0), ..r };
        let closes = w > ui.px(64.0) && (now || ui.hovered(r));
        let end = if closes { cross.x } else { r.x + r.w - ui.px(4.0) };
        let label = Rect { x, w: (end - x).max(0.0), ..r };
        let said = if tab.agent { format!("Agent · {name}") } else { name.clone() };
        let said = ui.fit(&said, size, Font::Text, label.w);
        ui.text_in(&said, label, size, if now { TEXT } else { DIM }, Font::Text, Some(label));
        let about = match (tab.agent, shared == Some(tab.id)) {
            (true, _) => format!("{name}\nThe agent works in this tab"),
            (_, true) => format!("{name}\nShared with the agent"),
            _ => name,
        };
        ui.hint(r, &about);
        ui.describe(format!("preview-tab:{}", tab.id), Role::Tab, about.replace('\n', ". "), r);
        if closes && icon(ui, cross, CLOSE, "Close this tab", &format!("preview-tab-close:{}", tab.id), true) {
            shut = Some(tab.id);
        } else if ui.clicked(r) {
            go = Some(i);
        }
    }
    let add = Rect { x: row.x + n as f32 * (w + gap), w: row.h, ..row };
    let full = n >= MOST_TABS;
    if icon(ui, add, ADD, if full { "Close a tab first: a chat has room for 8" } else { "New tab" }, "preview-tab-new", !full) {
        page.at = n - 1;
        page.add().editing = true;
        ui.input.pressed = false;
    }
    if let Some(i) = go.filter(|_| shut.is_none()) {
        page.tab().editing = false;
        page.at = i;
    }
    shut.into_iter().for_each(|id| page.close(id));
}

pub(super) fn icon(ui: &mut Ui, r: Rect, glyph: &str, tip: &str, key: &str, on: bool) -> bool {
    let size = ui.px(13.0);
    let hit = on && ui.button(r);
    let w = ui.measure(glyph, size, Font::Icon);
    ui.text_in(glyph, Rect { x: (r.x + (r.w - w) * 0.5).round(), ..r }, size, if on { TEXT } else { DIM }, Font::Icon, None);
    ui.hint(r, tip);
    ui.describe(key, Role::Button, tip, r);
    hit
}

pub(super) fn tab(ui: &mut Ui, previews: &mut Previews, a: &Agent, t: &Touched, view: Rect, focused: bool, found: Option<String>, close: &str, mark: &str, notice: &mut Option<(bool, String)>) -> Option<String> {
    let (size, row, gap) = (ui.px(12.5), ui.px(ROW_LIST), ui.px(S8));
    let started = previews.page(&a.id).started;
    if let Some(url) = found.filter(|_| !started) {
        previews.go(&a.id, Go::Url(url));
    }
    let mut view = view;
    if cfg!(windows) {
        strip(ui, previews.page(&a.id), Rect { h: row, ..view });
        let used = row + ui.px(super::S4);
        view = Rect { y: view.y + used, h: (view.h - used).max(0.0), ..view };
    }
    previews.rouse(&a.id);
    let page = previews.page(&a.id).tab();
    let input = *page.input.get_or_insert_with(|| {
        let input = ui.new_input();
        ui.set_input(input, "");
        input
    });
    let state = page.state.clone();
    let (url, back) = {
        let s = state.borrow();
        (s.url.clone(), s.back || !page.trail.is_empty() && s.url.starts_with("file:"))
    };
    let head = Rect { h: row, ..view };
    let body = Rect { y: view.y + row + gap, h: (view.h - row - gap).max(0.0), ..view };
    let mut x = head.x;
    let mut go = None;
    if cfg!(windows) {
        if icon(ui, Rect::new(x, head.y, row, row), BACK, "Back", "preview-back", back) {
            go = Some(Go::Back);
        }
        x += row + ui.px(2.0);
        if icon(ui, Rect::new(x, head.y, row, row), RELOAD, "Reload", "preview-reload", !url.is_empty()) {
            go = Some(Go::Reload);
        }
        x += row + gap;
    }
    let shut = Rect::new(head.x + head.w - row, head.y, row, row);
    if icon(ui, shut, CLOSE, close, "preview-close", true) {
        previews.page(&a.id).open = false;
    }
    let open = Rect { x: shut.x - row - ui.px(2.0), ..shut };
    let source = previews.page(&a.id).tab().file.as_ref().and_then(|f| f.to_str()).filter(|f| matches!(crate::artifacts::kind(f), Some("html" | "htm")) && t.files.contains_key(*f)).map(String::from);
    let mut end = open.x;
    let mut back_to = None;
    if let Some(path) = source {
        let w = ui.measure("Source", size, Font::Text) + ui.measure("Rendered", size, Font::Text) + ui.px(44.0);
        end -= w + gap;
        if super::artifacts::choice(ui, Rect::new(end, head.y, w, row), true, "preview-view") == Some(false) {
            back_to = Some(path);
        }
    }
    let page = previews.page(&a.id).tab();
    let edits = page.file.clone().filter(|f| !crate::artifacts::native(f) && !crate::artifacts::office(f)).map(|f| (f, page.line));
    let tip = edits.as_ref().map_or(if url.starts_with("file:") { "Open in its own app" } else { "Open in browser" }.into(), |(f, line)| super::editor::open_hint(&f.file_name().unwrap_or_default().to_string_lossy(), *line));
    if icon(ui, open, OPEN, &tip, "preview-open", !url.is_empty()) {
        if let Some((f, line)) = edits {
            let super::editor::Event::Notice(ok, said) = super::editor::open_at(&format!("{}:{line}:0", f.display())) else { return back_to };
            *notice = Some((ok, said));
        } else if url.starts_with("http") {
            crate::platform::browse(&url);
        } else {
            _ = crate::platform::open(&url);
        }
    }
    if cfg!(windows) {
        end -= row + ui.px(2.0);
        let r = Rect { x: end, ..shut };
        let tab = previews.page(&a.id).tab();
        let (on, can) = (tab.marking(), tab.markable());
        let t = ui.transition(&format!("preview-mark:{}", a.id), on, 0.12);
        if t > 0.0 {
            ui.fill(r, ui.px(ROUND), super::veil(SELECTED, SELECTED[3] * t));
        }
        let tip = if let Some(why) = tab.unfit().filter(|_| !on) { why } else if on { format!("Stop marking up the page ({mark} or Esc)") } else { format!("Mark up the page: click an element and write a note on it ({mark})") };
        let node = ui.access.len();
        if icon(ui, r, MARK, &tip, "preview-mark", can) {
            previews.page(&a.id).tab().mark(!on);
        }
        if let Some(n) = ui.access.get_mut(node) {
            n.value = Some(if on { "on" } else { "off" }.into());
        }
    }
    let field = Rect::new(x, head.y, (end - gap - x).max(0.0), row);
    let line = (size * LINE).round();
    let text = Rect::new(field.x + ui.px(S12), field.y + ((row - line) * 0.5).round(), (field.w - ui.px(S24)).max(0.0), line);
    ui.fill(field, ui.px(ROUND), HOVER);
    let page = previews.page(&a.id).tab();
    page.editing &= focused;
    if page.editing {
        if ui.key(NamedKey::Enter) {
            page.editing = false;
            let typed = ui.inputs[input].text();
            match address(&typed) {
                Some(u) => go = Some(Go::Url(u)),
                None if typed.trim().is_empty() => {}
                None => state.borrow_mut().error = Some(format!("{} is not a web address", typed.trim())),
            }
        } else if ui.key(NamedKey::Escape) || (ui.input.pressed && !ui.hovered(field)) {
            page.editing = false;
        } else {
            ui.input_field(input, text, size);
        }
    }
    if !page.editing {
        match url.is_empty() {
            true => {
                let shown = ui.fit("Type an address, such as localhost:5173", size, Font::Text, text.w);
                ui.text_in(&shown, text, size, DIM, Font::Text, Some(field))
            }
            false => {
                let shown = ui.fit(&url, size, Font::Text, text.w);
                ui.text_in(&shown, text, size, TEXT, Font::Text, Some(field))
            }
        };
        if focused && ui.clicked(field) {
            page.editing = true;
            ui.set_input(input, &url);
        }
    }
    let node = ui.access.len();
    ui.describe("preview-address", Role::UrlInput, "Address", field);
    ui.access[node].value = Some(url.clone());
    if let Some(to) = go {
        previews.go(&a.id, to);
    }

    let inner = Rect { x: body.x, w: body.w, ..ui.well(body) };
    let s = state.borrow();
    if !cfg!(windows) {
        ui.wrapped(&format!("{NEEDS_WINDOWS}. Open the page in your browser with the button above."), Vec2::new(inner.x, inner.y), size, DIM, Font::Text, inner.w, Some(inner));
    } else if let Some(e) = &s.broken {
        ui.wrapped(e, Vec2::new(inner.x, inner.y), size, AMBER, Font::Text, inner.w, Some(inner));
        let link = Rect::new(inner.x, inner.y + line * 1.5, ui.measure("Get the WebView2 runtime", size, Font::Text), line);
        ui.text_in("Get the WebView2 runtime", link, size, TEXT, Font::Text, Some(inner));
        ui.fill(Rect::new(link.x, link.y + link.h - ui.px(1.0), link.w, ui.px(1.0)).intersect(&inner), 0.0, super::LINK_LINE);
        ui.describe("preview-runtime", Role::Link, "Get the WebView2 runtime", link);
        if ui.clicked(link) {
            crate::platform::browse(RUNTIME);
        }
    } else if s.url.is_empty() {
        let note = s.error.clone().unwrap_or_else(|| if started { "Type an address above and press Enter." } else { "No dev server found in this chat yet. Type an address above and press Enter." }.into());
        ui.wrapped(&note, Vec2::new(inner.x, inner.y), size, DIM, Font::Text, inner.w, Some(inner));
    } else {
        let what = if s.title.is_empty() { s.url.clone() } else { s.title.clone() };
        match (s.loading, &s.error) {
            (true, _) => ui.loading(&format!("Loading {}", s.url), Rect { h: line, ..inner }, size, DIM, Some(inner)),
            (_, Some(e)) => _ = ui.wrapped(&format!("Could not load {}: {e}", s.url), Vec2::new(inner.x, inner.y), size, DIM, Font::Text, inner.w, Some(inner)),
            _ => {
                let shown = ui.fit(&what, size, Font::Text, inner.w);
                ui.text_in(&shown, Rect { h: line, ..inner }, size, DIM, Font::Text, Some(inner));
            }
        }
        drop(s);
        ui.native(&previews.page(&a.id).tab().key(), body);
    }
    back_to
}
