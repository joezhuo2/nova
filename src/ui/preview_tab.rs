use super::{AMBER, DIM, Font, HOVER, LINE, Rect, TEXT, Ui, ROUND, ROW_LIST, S12, S24, S8};
use crate::agents::{Agent, Touched};
use crate::preview::{Go, NEEDS_WINDOWS, Previews, RUNTIME, address};
use accesskit::Role;
use glam::Vec2;
use winit::keyboard::NamedKey;

const BACK: &str = "\u{E76B}";
const RELOAD: &str = "\u{E72C}";
const OPEN: &str = "\u{E8A7}";
const CLOSE: &str = "\u{E711}";

pub(super) fn icon(ui: &mut Ui, r: Rect, glyph: &str, tip: &str, key: &str, on: bool) -> bool {
    let size = ui.px(13.0);
    let hit = on && ui.button(r);
    let w = ui.measure(glyph, size, Font::Icon);
    ui.text_in(glyph, Rect { x: (r.x + (r.w - w) * 0.5).round(), ..r }, size, if on { TEXT } else { DIM }, Font::Icon, None);
    ui.hint(r, tip);
    ui.describe(key, Role::Button, tip, r);
    hit
}

pub(super) fn tab(ui: &mut Ui, previews: &mut Previews, a: &Agent, t: &Touched, view: Rect, focused: bool, found: Option<String>, close: &str, notice: &mut Option<(bool, String)>) -> Option<String> {
    let (size, row, gap) = (ui.px(12.5), ui.px(ROW_LIST), ui.px(S8));
    if let Some(url) = found.filter(|_| !previews.page(&a.id).started) {
        previews.go(&a.id, Go::Url(url));
    }
    let page = previews.page(&a.id);
    let input = *page.input.get_or_insert_with(|| ui.new_input());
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
    let source = previews.page(&a.id).file.as_ref().and_then(|f| f.to_str()).filter(|f| matches!(crate::artifacts::kind(f), Some("html" | "htm")) && t.files.contains_key(*f)).map(String::from);
    let mut end = open.x;
    let mut back_to = None;
    if let Some(path) = source {
        let w = ui.measure("Source", size, Font::Text) + ui.measure("Rendered", size, Font::Text) + ui.px(44.0);
        end -= w + gap;
        if super::artifacts::choice(ui, Rect::new(end, head.y, w, row), true, "preview-view") == Some(false) {
            back_to = Some(path);
        }
    }
    let page = previews.page(&a.id);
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
    let field = Rect::new(x, head.y, (end - gap - x).max(0.0), row);
    let line = (size * LINE).round();
    let text = Rect::new(field.x + ui.px(S12), field.y + ((row - line) * 0.5).round(), (field.w - ui.px(S24)).max(0.0), line);
    ui.fill(field, ui.px(ROUND), HOVER);
    let page = previews.page(&a.id);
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
        let note = s.error.clone().unwrap_or_else(|| "No dev server found in this chat yet. Type an address above and press Enter.".into());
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
        ui.native(&a.id, body);
    }
    back_to
}
