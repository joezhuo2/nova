use super::*;
use crate::term::{Cell, Screen, Term};
use std::sync::Mutex;

const TERMINAL_BACK: u8 = 90;

pub fn copied(ui: &mut Ui, key: &str, screen: &Mutex<Screen>) {
    let Some((from, to)) = ui.grid_range(key) else { return };
    if !ui.copy_key() {
        return;
    }
    let s = screen.lock().unwrap();
    let picked: Vec<String> = (from.0..=to.0.min(s.lines.len().saturating_sub(1)))
        .map(|r| {
            let line = &s.lines[r];
            let (start, end) = (if r == from.0 { from.1 } else { 0 }, if r == to.0 { to.1 } else { line.len() });
            line[start.min(line.len())..end.min(line.len())].iter().map(|c| c.ch).collect::<String>().trim_end().to_string()
        })
        .collect();
    Ui::copy(picked.join("\n"));
    ui.grid = None;
}

pub fn typed(ui: &mut Ui, t: &mut Term) -> bool {
    let mut kept = Vec::new();
    let mut typed = false;
    let mods = ui.input.mods;
    let m = 1 + mods.shift_key() as u8 + 2 * mods.alt_key() as u8 + 4 * mods.control_key() as u8;
    let csi = |end: char| if m > 1 { format!("\x1b[1;{m}{end}") } else { format!("\x1b[{end}") }.into_bytes();
    let tilde = |n: u8| if m > 1 { format!("\x1b[{n};{m}~") } else { format!("\x1b[{n}~") }.into_bytes();
    for k in std::mem::take(&mut ui.input.keys) {
        let bytes: Option<Vec<u8>> = match &k {
            Key::Preedit(_) => None,
            Key::Text(s) => Some(s.as_bytes().to_vec()),
            Key::Named(n) => match n {
                NamedKey::Enter => Some(b"\r".to_vec()),
                NamedKey::Backspace if mods.control_key() => Some(b"\x1b[8;14;127;1;8;1_\x1b[8;14;127;0;8;1_".to_vec()),
                NamedKey::Backspace => Some(vec![0x7f]),
                NamedKey::Tab if ui.input.mods.shift_key() => Some(b"\x1b[Z".to_vec()),
                NamedKey::Tab => Some(b"\t".to_vec()),
                NamedKey::Escape => Some(vec![0x1b]),
                NamedKey::Space => Some(b" ".to_vec()),
                NamedKey::ArrowUp => Some(csi('A')),
                NamedKey::ArrowDown => Some(csi('B')),
                NamedKey::ArrowRight => Some(csi('C')),
                NamedKey::ArrowLeft => Some(csi('D')),
                NamedKey::Home => Some(csi('H')),
                NamedKey::End => Some(csi('F')),
                NamedKey::Delete => Some(tilde(3)),
                NamedKey::PageUp => Some(tilde(5)),
                NamedKey::PageDown => Some(tilde(6)),
                _ => None,
            },
            Key::Shortcut(c) if c == "Ctrl+V" || c == "Ctrl+Shift+V" => arboard::Clipboard::new().and_then(|mut c| c.get_text()).ok().map(|s| s.replace("\r\n", "\r").replace('\n', "\r").into_bytes()),
            Key::Shortcut(c) => match c.strip_prefix("Ctrl+").map(str::as_bytes) {
                Some(&[l]) if l.is_ascii_uppercase() => Some(vec![l - b'A' + 1]),
                _ => None,
            },
        };
        match bytes {
            Some(b) => {
                t.write(&b);
                typed = true;
            }
            None => kept.push(k),
        }
    }
    ui.input.keys = kept;
    if typed {
        ui.typed_at = ui.time;
        ui.grid = None;
    }
    typed
}

pub struct Look {
    pub size: f32,
    pub cell: Vec2,
    pub pad: f32,
    pub rows: usize,
    pub lit: bool,
}

pub fn paint(ui: &mut Ui, key: &str, s: &Screen, view: Rect, clip: Rect, top: f32, look: &Look) {
    let (size, cw, lh) = (look.size, look.cell.x, look.cell.y);
    let sel = ui.grid_range(key);
    let first = ((view.y - top) / lh).floor().max(0.0) as usize;
    let x0 = view.x + look.pad;
    let tone = |c: &Cell| (c.inverse, c.bg, if c.faint { DIM } else { c.fg.map_or(TEXT, |f| [f[0], f[1], f[2], 255]) });
    for (i, line) in s.lines.iter().enumerate().skip(first).take(look.rows + 2) {
        let y = top + i as f32 * lh;
        if let Some((from, to)) = sel.filter(|(f, t)| (f.0..=t.0).contains(&i)) {
            let (c0, c1) = (if i == from.0 { from.1 } else { 0 }, if i == to.0 { to.1 } else { line.len() });
            if c1 > c0 {
                ui.fill(Rect::new(x0 + c0 as f32 * cw, y, (c1 - c0) as f32 * cw, lh).intersect(&clip), 0.0, MARKED);
            }
        }
        let hidden: Option<Vec<char>> = crate::privacy::on().then(|| crate::privacy::grid(&line.iter().map(|c| c.ch).collect::<String>()).chars().collect());
        let mut start = 0;
        while start < line.len() {
            let (inverse, bg, color) = tone(&line[start]);
            let end = line[start..].iter().position(|c| tone(c) != (inverse, bg, color)).map_or(line.len(), |n| start + n);
            let back = if inverse { Some(MARKED) } else { bg.map(|[r, g, b]| inspect::linear([r, g, b, TERMINAL_BACK]).map(|c| c as f32 / 255.0)) };
            if let Some(back) = back {
                ui.fill(Rect::new(x0 + start as f32 * cw, y, (end - start) as f32 * cw, lh).intersect(&clip), 0.0, back);
            }
            let run: String = hidden.as_ref().and_then(|h| h.get(start..end)).map_or_else(|| line[start..end].iter().map(|c| c.ch).collect(), |h| h.iter().collect());
            if !run.trim().is_empty() {
                ui.text_as(&run, Vec2::new(x0 + start as f32 * cw, y), size, color, Font::Mono, Some(clip));
            }
            start = end;
        }
    }
    if look.lit && s.show_cursor && ui.caret_lit() {
        let (row, col) = s.cursor;
        let at = Rect::new(x0 + col as f32 * cw, top + (s.top() + row) as f32 * lh, (ui.scale * 1.5).round().max(1.0), lh).intersect(&clip);
        ui.fill(at, 0.0, CARET);
    }
}

pub fn tail(s: &Screen, rows: usize) -> String {
    let lines: Vec<String> = s.lines.iter().rev().take(rows).rev().map(|l| l.iter().map(|c| c.ch).collect::<String>().trim_end().to_string()).collect();
    lines.join("\n").trim().to_string()
}
