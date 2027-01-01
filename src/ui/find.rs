use super::*;

pub(super) fn walk(root: &Path) -> Vec<String> {
    let (mut out, mut dirs) = (Vec::new(), vec![root.to_path_buf()]);
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || matches!(name.as_str(), "target" | "node_modules") {
                continue;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => dirs.push(e.path()),
                Ok(_) => out.extend(e.path().strip_prefix(root).ok().map(|p| p.to_string_lossy().replace('\\', "/"))),
                Err(_) => {}
            }
            if out.len() >= FILES {
                return out;
            }
        }
    }
    out
}

pub(super) fn fuzzy(files: &[String], q: &str) -> Vec<String> {
    let q = q.to_lowercase();
    let fits = |path: &str| {
        let mut rest = q.chars().peekable();
        path.to_lowercase().chars().for_each(|c| _ = rest.next_if_eq(&c));
        rest.peek().is_none()
    };
    let mut hits: Vec<&String> = files.iter().filter(|f| fits(f)).collect();
    hits.sort_by_key(|f| (!f.rsplit('/').next().unwrap_or(f).to_lowercase().contains(&q), f.len()));
    hits.into_iter().take(MENU_FILES).map(|f| format!("@{f}")).collect()
}

/// The Diff tab's file tree, or while searching a field with the matching files below it; returns a picked file.
pub(super) fn finds(folder: &Path, path: &str, query: &str) -> bool {
    Path::new(path).strip_prefix(folder).map_or(path.to_string(), |r| r.display().to_string()).to_lowercase().contains(query.trim())
}

pub(super) fn find_files(ui: &mut Ui, p: &mut Panel, input: usize, folder: &Path, all: &[(&str, &[Hunk])], whose: &dyn Fn(&str) -> Option<String>, tree: Rect) -> Option<Option<String>> {
    let (size, row, pad) = (ui.px(12.5), ui.px(ROW_LIST), ui.px(S8));
    let head = Rect { x: tree.x - pad, w: tree.w + pad * 2.0, h: row, ..tree };
    let rest = Rect { y: tree.y + row + ui.px(S4), h: (tree.h - row - ui.px(S4)).max(0.0), ..tree };
    let rel = |path: &str| Path::new(path).strip_prefix(folder).map_or(path.to_string(), |r| r.display().to_string());
    let iw = ui.measure(FIND, size, Font::Icon);
    if !p.finding {
        let icon = Rect::new(head.x + head.w - row, head.y, row, row);
        if ui.button(icon) {
            (p.finding, p.find_sel) = (true, 0);
            ui.set_input(input, "");
        }
        ui.text_in(FIND, Rect { x: icon.x + (row - iw) * 0.5, ..icon }, size, DIM, Font::Icon, None);
        ui.hint(icon, "Search the changed files");
        ui.describe("find-files", Role::Button, "Search the changed files", icon);
        ui.text_in("Changed files", Rect { x: head.x + pad, w: head.w - row - pad, ..head }, size, DIM, Font::Text, Some(head));
        return inspect::file_tree(ui, p.aim.as_deref().unwrap_or_default(), all, whose, folder, p.diff_file.as_deref(), &mut p.tree_scroll, rest);
    }
    let query = ui.inputs[input].text().to_lowercase();
    let mut paths: Vec<&str> = all.iter().map(|f| f.0).collect();
    paths.dedup();
    let found: Vec<&str> = paths.into_iter().filter(|f| finds(folder, f, &query)).collect();
    p.find_sel = p.find_sel.min(found.len().saturating_sub(1));
    let mut picked = None;
    if ui.key(NamedKey::ArrowDown) {
        p.find_sel = (p.find_sel + 1).min(found.len().saturating_sub(1));
    }
    if ui.key(NamedKey::ArrowUp) {
        p.find_sel = p.find_sel.saturating_sub(1);
    }
    if ui.key(NamedKey::Enter) {
        picked = found.get(p.find_sel).copied();
    }
    if ui.key(NamedKey::Escape) || (ui.input.pressed && !ui.hovered(tree)) {
        p.finding = false;
    }
    ui.fill(head, ui.px(ROUND), HOVER);
    ui.text_in(FIND, Rect { x: head.x + pad, ..head }, size, DIM, Font::Icon, Some(head));
    let field = Rect::new(head.x + pad * 2.0 + iw, head.y + ((row - (size * LINE).round()) * 0.5).round(), head.w - pad * 2.0 - iw - row, (size * LINE).round());
    ui.input_field(input, field, size);
    if !query.is_empty() {
        let clear = Rect::new(head.x + head.w - row, head.y, row, row);
        if ui.button(clear) {
            ui.set_input(input, "");
        }
        let w = ui.measure(CROSS, size, Font::Icon);
        ui.text_in(CROSS, Rect { x: (clear.x + (row - w) * 0.5).round(), ..clear }, size, DIM, Font::Icon, Some(head));
        ui.hint(clear, "Clear the search");
        ui.describe("find-clear", Role::Button, "Clear the search", clear);
    }
    if query.is_empty() {
        ui.text_in("Search files", Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, Font::Text, Some(head));
    }
    let node = ui.access.len();
    ui.describe("find-field", Role::SearchInput, "Search the changed files", head);
    ui.access[node].value = Some(query.clone());
    let view = ui.well(rest);
    if found.is_empty() {
        ui.text_in("No files match", Rect { x: view.x + pad, h: row, ..view }, size, DIM, Font::Text, Some(view));
    }
    for (i, path) in found.iter().enumerate() {
        let r = Rect::new(view.x, view.y + i as f32 * row, view.w, row);
        let shown = r.intersect(&view);
        if shown.h < 1.0 {
            break;
        }
        if i == p.find_sel || ui.hovered(shown) {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        let name = Path::new(path).file_name().map_or(path.to_string(), |n| n.to_string_lossy().into_owned());
        let at = Rect { x: r.x + pad, w: r.w - pad * 2.0, ..r };
        let nw = ui.text_in(&name, at, size, TEXT, Font::Text, Some(shown));
        let dir = Path::new(&rel(path)).parent().map(|d| d.display().to_string()).unwrap_or_default();
        let dw = ui.text_in(&dir, Rect { x: at.x + nw + pad, w: (at.w - nw - pad).max(0.0), ..at }, ui.px(11.5), DIM, Font::Text, Some(shown));
        let by = whose(path);
        if let Some(by) = &by {
            ui.text_in(inspect::SHARED, Rect { x: at.x + nw + dw + pad * if dw > 0.0 { 2.0 } else { 1.0 }, ..at }, ui.px(12.0), DIM, Font::Icon, Some(shown));
            ui.hint(shown, by);
        }
        ui.describe(format!("found:{i}"), Role::ListItem, by.map_or(rel(path), |by| format!("{}, {by}", rel(path))), shown);
        if ui.clicked(shown) {
            picked = Some(path);
        }
    }
    let picked = picked?;
    p.finding = false;
    Some(Some(picked.to_string()))
}

/// The find bar of a chat; returns the message and the match in it to mark, whether to scroll to it, and how many older messages to load first.
pub(super) fn find_chat(ui: &mut Ui, p: &mut Panel, input: usize, a: &Agent, bar: Rect) -> (Option<(usize, usize, bool)>, Option<usize>) {
    let (size, pad, row) = (ui.px(12.5), ui.px(8.0), bar.h);
    let close = Rect::new(bar.x + bar.w - row, bar.y, row, row);
    if ui.key(NamedKey::Escape) || ui.button(close) {
        p.finding = false;
        return (None, None);
    }
    let older = if ui.input.mods.shift_key() { -1 } else { 1 };
    let step = if ui.key(NamedKey::Enter) { older } else { ui.key(NamedKey::ArrowUp) as i32 - ui.key(NamedKey::ArrowDown) as i32 };
    let before = ui.inputs[input].text();
    ui.fill(bar, ui.px(ROUND), HOVER);
    let iw = ui.text_in(FIND, Rect { x: bar.x + pad, ..bar }, size, DIM, Font::Icon, Some(bar));
    let line = (size * LINE).round();
    let field = Rect::new(bar.x + pad * 2.0 + iw, bar.y + ((row - line) * 0.5).round(), bar.w - pad * 3.0 - iw - row - ui.px(90.0), line);
    ui.input_field(input, field, size);
    let typed = ui.inputs[input].text();
    let query = typed.trim().to_lowercase();
    if typed.is_empty() {
        ui.text_in("Search this chat", Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, Font::Text, Some(bar));
    }
    ui.find = query.clone();
    let mut found = Vec::new();
    let pins = ui.pins.clone();
    for (i, m) in a.messages.iter().enumerate().rev().filter(|m| !query.is_empty() && !m.1.marker) {
        let text = inspect::shown_text(m, &pins);
        let sent = if m.typed() { ui.attached(text) } else { None };
        let text = sent.as_ref().map_or(text, |s| &s.0);
        let (quotes, text) = if m.typed() { quote::parts(text) } else { (Vec::new(), text) };
        let n = quotes.iter().map(|(quote, q)| ui.occurrences(q, *quote)).sum::<usize>() + ui.occurrences(text, !m.user && !m.thinking);
        found.extend((0..n).rev().map(|k| (false, i, k)));
    }
    earlier(p, a, &query);
    found.extend(p.older.iter().flat_map(|o| o.hits.iter().map(|&(j, k)| (true, j, k))));
    p.find_sel = if typed == before { (p.find_sel as i32 + step).rem_euclid(found.len().max(1) as i32) as usize } else { 0 };
    let count = match (query.is_empty(), found.len()) {
        (true, _) => String::new(),
        (false, 0) => "No matches".into(),
        (false, n) => ui.counted(&format!("find:{}", a.id), [p.find_sel as f64 + 1.0, n as f64], |[at, n]| format!("{at} of {n}")),
    };
    let cw = ui.measure(&count, size, Font::Text);
    ui.text_in(&count, Rect { x: close.x - cw - pad * 0.5, ..bar }, size, DIM, Font::Text, Some(bar));
    let w = ui.measure(CROSS, size, Font::Icon);
    ui.text_in(CROSS, Rect { x: (close.x + (row - w) * 0.5).round(), ..close }, size, DIM, Font::Icon, Some(bar));
    ui.hint(close, "Close the search (Esc)");
    ui.describe("find-close", Role::Button, "Close the search", close);
    let node = ui.access.len();
    ui.describe("find-field", Role::SearchInput, "Search this chat, Enter for the match before, Shift+Enter for the one after", Rect { w: bar.w - row, ..bar });
    ui.access[node].value = Some(if count.is_empty() { typed.clone() } else { format!("{typed}, {count}") });
    let moved = typed != before || step != 0 || (!a.lean && std::mem::take(&mut p.find_jump));
    match found.get(p.find_sel) {
        Some(&(false, i, k)) => (Some((i, k, moved)), None),
        Some(&(true, j, _)) if moved => {
            p.find_jump = true;
            (None, Some(a.past.len() - j.saturating_sub(OLDER_AROUND)))
        }
        _ => (None, None),
    }
}

pub(super) struct Older {
    id: String,
    query: String,
    past: usize,
    hits: Vec<(usize, usize)>,
}

pub(super) fn earlier(p: &mut Panel, a: &Agent, query: &str) {
    if p.older.as_ref().is_some_and(|o| o.id == a.id && o.query == query && o.past == a.past.len()) {
        return;
    }
    let counts = a.past.iter().enumerate().rev().filter(|(_, m)| !query.is_empty() && !m.marker).map(|(j, m)| (j, m.text.to_lowercase().matches(query).count()));
    let hits = counts.flat_map(|(j, n)| (0..n).rev().map(move |k| (j, k))).collect();
    p.older = Some(Older { id: a.id.clone(), query: query.into(), past: a.past.len(), hits });
}
