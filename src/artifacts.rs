use crate::agents::Agent;
use roxmltree::{Document, Node};
use std::collections::HashMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

pub const ROWS: usize = 2000;
const KINDS: [&str; 6] = ["docx", "xlsx", "pptx", "pdf", "html", "htm"];
const MAX_HTML: usize = 1_800_000;
const MAX_ENTRY: usize = 64 << 20;
const MAX_FILE: u64 = 200 << 20;
const COLUMNS: usize = 200;
const STYLE: &str = "body{font:14px/1.5 'Segoe UI',system-ui,sans-serif;margin:24px 32px;color:#1d1d1f;background:#fff}table{border-collapse:collapse;margin:8px 0 20px}td{border:1px solid #d0d0d0;padding:3px 8px;vertical-align:top}h2.sheet{font-size:15px;margin:16px 0 4px}section{border:1px solid #ddd;border-radius:8px;padding:12px 18px;margin:0 0 16px}.n{font-size:12px;color:#777;margin:0 0 6px}.cut{color:#a15c00}";
pub const ONLINE: &str = "claude.ai";
pub const LINKED: &str = "https://nova-file";
const DARK: &str = "html{color-scheme:dark}body{color:#e6e8ee;background:#0f1115;margin:0}article{max-width:820px;margin:0 auto;padding:20px 28px}a{color:#aad2ff}h1,h2{border-bottom:1px solid #2a2d35;padding-bottom:6px}td,th{border:1px solid #2f333c;padding:4px 10px}blockquote{margin:0;padding:0 14px;border-left:3px solid #3a3f4a;color:#b4b8c2}blockquote[class]{color:inherit;border-color:var(--c);margin:14px 0;padding:8px 14px}blockquote[class]>p{margin:6px 0}blockquote[class]::before{content:var(--t);color:var(--c);font-weight:600}.markdown-alert-note{--c:#4c9aff;--t:\"Note\"}.markdown-alert-tip{--c:#4fc27a;--t:\"Tip\"}.markdown-alert-important{--c:#b48cff;--t:\"Important\"}.markdown-alert-warning{--c:#e0a53a;--t:\"Warning\"}.markdown-alert-caution{--c:#ff6b64;--t:\"Caution\"}hr{border:0;border-top:1px solid #2a2d35}code{font:13px Consolas,monospace;background:#1c1f26;border-radius:4px;padding:1px 5px}article pre{background:#1c1f26;border-radius:8px;padding:12px 14px;overflow:auto}article pre code{padding:0}body>pre{font:13px/1.55 Consolas,monospace;margin:0;padding:10px 0;tab-size:4}body>pre div{padding-right:16px;min-height:1.55em;width:max-content;min-width:100%;box-sizing:border-box}body>pre i{display:inline-block;width:48px;margin-right:16px;text-align:right;font-style:normal;color:#5c6270;user-select:none}body>pre b{font-weight:400}.hit{background:#2a3550;outline:0}pre .c{color:#7d828e}pre .q{color:#b0e0a8}pre .n{color:#ffc8a0}pre .k{color:#c4aaff}";

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Made {
    pub path: String,
    pub at: u64,
    pub shell: bool,
    pub call: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub path: PathBuf,
    pub name: String,
    pub kind: &'static str,
    pub size: Option<u64>,
    pub at: u64,
}

pub fn kind(path: &str) -> Option<&'static str> {
    let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    KINDS.into_iter().find(|k| *k == ext)
}

pub fn publishes(tool: &str, input: &serde_json::Value) -> Option<String> {
    let named = |v: &serde_json::Value| v["title"].as_str().map(String::from);
    if let Some((_, what)) = tool.split_once("Claude_Docs__") {
        return matches!(what, "create" | "batch" | "update").then(|| named(&input["payload"]).unwrap_or_default());
    }
    let shows = tool == "Artifact" && matches!(input["action"].as_str(), None | Some("publish" | "open")) && input["asset"] != true;
    let stem = || Some(Path::new(input["file_path"].as_str()?).file_stem()?.to_string_lossy().into_owned());
    shows.then(|| named(input).or_else(stem).unwrap_or_default())
}

pub fn published(text: &str) -> Option<String> {
    text.match_indices("https://").find_map(|(at, _)| {
        let rest = &text[at + 8..];
        let path = rest.strip_prefix("claude.ai/").or_else(|| rest.strip_prefix("preview.claude.ai/"))?;
        let id = path.strip_prefix("artifact/").or_else(|| path.strip_prefix("code/artifact/"))?;
        let len = id.find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_').unwrap_or(id.len());
        (len > 0).then(|| text[at..at + 8 + rest.len() - id.len() + len].to_string())
    })
}

pub fn native(path: &Path) -> bool {
    let ext = path.extension().map_or(String::new(), |e| e.to_string_lossy().to_ascii_lowercase());
    ["html", "htm", "pdf", "png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"].contains(&ext.as_str())
}

pub fn office(path: &Path) -> bool {
    path.to_str().and_then(kind).is_some_and(|k| matches!(k, "docx" | "xlsx" | "pptx"))
}

pub fn shows(path: &Path, size: u64) -> bool {
    cfg!(windows) && (native(path) || size <= MAX_FILE)
}

pub fn mentioned(command: &str) -> Vec<String> {
    let lower = command.to_ascii_lowercase();
    let b = command.as_bytes();
    let mut found: Vec<(usize, String)> = Vec::new();
    for ext in KINDS {
        let dot = format!(".{ext}");
        for (at, _) in lower.match_indices(&dot) {
            let end = at + dot.len();
            if b.get(end).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
                continue;
            }
            let quoted = match b.get(end) {
                Some(&q) if q == b'"' || q == b'\'' => command[..at].rfind(q as char).map(|s| s + 1).filter(|&s| !command[s..at].contains('\n')),
                _ => None,
            };
            let start = quoted.unwrap_or_else(|| command[..at].rfind(|c: char| c.is_whitespace() || "\"'`=(),<>|;&".contains(c)).map_or(0, |s| s + command[s..].chars().next().map_or(1, char::len_utf8)));
            let path = &command[start..end];
            if path.len() > dot.len() && !path.contains("://") && !path.contains(['*', '$']) && !found.iter().any(|f| f.1 == path) {
                found.push((start, path.into()));
            }
        }
    }
    found.sort();
    found.into_iter().map(|f| f.1).collect()
}

pub fn resolve(folder: &Path, path: &str) -> PathBuf {
    let b = path.as_bytes();
    if cfg!(windows) && b.len() > 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b'/' {
        return PathBuf::from(format!("{}:{}", (b[1] as char).to_ascii_uppercase(), &path[2..]));
    }
    folder.join(path)
}

pub fn cards(a: &Agent, mut stat: impl FnMut(&Path) -> Option<(u64, u64)>) -> Vec<Card> {
    let far = crate::remote::split(&a.folder).is_some();
    a.made
        .iter()
        .filter_map(|m| {
            if m.path.starts_with("https://") {
                let name = if m.title.is_empty() { "Claude page".into() } else { m.title.clone() };
                return Some(Card { path: PathBuf::from(&m.path), name, kind: ONLINE, size: None, at: m.at });
            }
            let kind = kind(&m.path).filter(|_| !far)?;
            let path = resolve(&a.folder, &m.path);
            let seen = stat(&path);
            if m.shell && !seen.is_some_and(|(_, t)| t + 5 >= m.at) {
                return None;
            }
            let name = path.file_name().map_or(m.path.clone(), |n| n.to_string_lossy().into_owned());
            Some(Card { path, name, kind, size: seen.map(|s| s.0), at: m.at })
        })
        .collect()
}

pub fn stat(path: &Path) -> Option<(u64, u64)> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some((m.len(), t))
}

pub fn size(bytes: u64) -> String {
    match bytes {
        b if b < 1024 => format!("{b} B"),
        b if b < 1024 * 1024 => format!("{:.0} KB", b as f64 / 1024.0),
        b if b < 1024 * 1024 * 1024 => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
        b => format!("{:.1} GB", b as f64 / (1024.0 * 1024.0 * 1024.0)),
    }
}

#[cfg(any(windows, test))]
pub fn linked(url: &str) -> Option<PathBuf> {
    let path = url.strip_prefix(LINKED)?.split(['#', '?']).next()?;
    let path = crate::ui::media::locate(&format!("file://{path}"), Path::new(""));
    (!crate::ui::media::far(&path, Path::new(""))).then(|| path.into())
}

pub fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from(if text.starts_with('/') { "file://" } else { "file:///" });
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => url.push(b as char),
            _ => _ = write!(url, "%{b:02X}"),
        }
    }
    url
}

pub fn convert(path: &Path, line: u32) -> Result<String, String> {
    let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let len = std::fs::metadata(path).map_err(|e| format!("Could not read {name}: {e}"))?.len();
    if len > MAX_FILE {
        return Err(format!("{name} is too big to preview"));
    }
    let data = std::fs::read(path).map_err(|e| format!("Could not read {name}: {e}"))?;
    if !office(path) {
        return text(path, &name, &data, line).ok_or_else(|| format!("{name} is not a text file"));
    }
    let zip = Zip::open(&data).ok_or_else(|| format!("{name} is not a valid Office file"))?;
    let body = match path.to_str().and_then(kind) {
        Some("docx") => docx(&zip),
        Some("xlsx") => xlsx(&zip),
        Some("pptx") => pptx(&zip),
        _ => None,
    }
    .ok_or_else(|| format!("Could not read the contents of {name}"))?;
    Ok(page(&name, &body))
}

fn text(path: &Path, name: &str, data: &[u8], line: u32) -> Option<String> {
    use crate::ui::syntax::{Tone, spans};
    if data.iter().take(8192).any(|b| *b == 0) {
        return None;
    }
    let src = String::from_utf8_lossy(data);
    let ext = path.extension().map_or(String::new(), |e| e.to_string_lossy().to_ascii_lowercase());
    let mut body = format!("<style>{DARK}</style>");
    if matches!(ext.as_str(), "md" | "markdown") && src.len() < MAX_HTML / 2 {
        use pulldown_cmark::{Event, Options, Parser, html};
        let folder = file_url(path.parent().unwrap_or(path)).replacen("file://", LINKED, 1);
        _ = write!(body, "<base href=\"{folder}/\"><article>");
        let parts = Parser::new_ext(&src, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_GFM);
        html::push_html(&mut body, parts.map(|e| match e {
            Event::Html(h) => Event::Html(still(&h).into()),
            Event::InlineHtml(h) => Event::InlineHtml(still(&h).into()),
            e => e,
        }));
        body.push_str("</article>");
        return Some(page(name, &body));
    }
    let (mut at, mut n) = (0, 1);
    let row = |n: u32| if n == line { format!("<div class=\"hit\" tabindex=\"-1\" autofocus><i>{n}</i>") } else { format!("<div><i>{n}</i>") };
    body.push_str("<pre>");
    body.push_str(&row(n));
    for (end, tone) in spans(&src, &ext) {
        let class = match tone {
            Tone::Plain => "p",
            Tone::Comment => "c",
            Tone::Quoted => "q",
            Tone::Number => "n",
            Tone::Keyword => "k",
        };
        for (i, part) in src[std::mem::replace(&mut at, end)..end].split('\n').enumerate() {
            if i > 0 {
                body.push_str("</div>");
                if cut(&mut body) {
                    return Some(page(name, &body));
                }
                n += 1;
                body.push_str(&row(n));
            }
            let part = part.trim_end_matches('\r');
            if !part.is_empty() {
                _ = write!(body, "<b class=\"{class}\">{}</b>", esc(part));
            }
        }
    }
    body.push_str("</div></pre>");
    Some(page(name, &body))
}

fn still(html: &str) -> String {
    let (lower, mut out, mut at) = (html.to_ascii_lowercase(), String::with_capacity(html.len()), 0);
    for (i, _) in lower.match_indices("<meta") {
        out += &html[at..i];
        out += "&lt;";
        at = i + 1;
    }
    out + &html[at..]
}

fn page(title: &str, body: &str) -> String {
    format!("<!doctype html><html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\"><title>{}</title><style>{STYLE}</style></head><body>{body}</body></html>", esc(title))
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

struct Entry {
    name: String,
    method: usize,
    size: usize,
    offset: usize,
}

pub struct Zip<'a> {
    data: &'a [u8],
    entries: Vec<Entry>,
}

fn le(d: &[u8], at: usize, n: usize) -> Option<usize> {
    d.get(at..at + n).map(|b| b.iter().rev().fold(0, |v, &x| (v << 8) | x as usize))
}

impl<'a> Zip<'a> {
    pub fn open(data: &'a [u8]) -> Option<Self> {
        let from = data.len().saturating_sub(22 + 65535);
        let end = (from..data.len().saturating_sub(21)).rev().find(|&i| data[i..i + 4] == [0x50, 0x4b, 5, 6])?;
        let (count, mut at) = (le(data, end + 10, 2)?, le(data, end + 16, 4)?);
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            if data.get(at..at + 4)? != [0x50, 0x4b, 1, 2] {
                return None;
            }
            let (nlen, xlen, clen) = (le(data, at + 28, 2)?, le(data, at + 30, 2)?, le(data, at + 32, 2)?);
            let name = String::from_utf8_lossy(data.get(at + 46..at + 46 + nlen)?).into_owned();
            entries.push(Entry { name, method: le(data, at + 10, 2)?, size: le(data, at + 20, 4)?, offset: le(data, at + 42, 4)? });
            at += 46 + nlen + xlen + clen;
        }
        Some(Zip { data, entries })
    }

    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let e = self.entries.iter().find(|e| e.name == name)?;
        let (d, o) = (self.data, e.offset);
        if d.get(o..o + 4)? != [0x50, 0x4b, 3, 4] {
            return None;
        }
        let start = o + 30 + le(d, o + 26, 2)? + le(d, o + 28, 2)?;
        let raw = d.get(start..start.checked_add(e.size)?)?;
        match e.method {
            0 => Some(raw.to_vec()),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, MAX_ENTRY).ok(),
            _ => None,
        }
    }

    fn text(&self, name: &str) -> Option<String> {
        String::from_utf8(self.read(name)?).ok()
    }

    fn rels(&self, of: &str, base: &str) -> HashMap<String, String> {
        let Some(xml) = self.text(of) else { return HashMap::new() };
        let Ok(doc) = Document::parse(&xml) else { return HashMap::new() };
        doc.descendants()
            .filter(|n| n.has_tag_name("Relationship"))
            .filter_map(|n| {
                let target = n.attribute("Target")?;
                let full = match target.strip_prefix('/') {
                    Some(t) => t.to_string(),
                    None => format!("{base}{target}"),
                };
                Some((n.attribute("Id")?.to_string(), full))
            })
            .collect()
    }
}

fn attr<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}

fn rid<'a>(n: Node<'a, '_>) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == "id" && a.namespace().is_some()).map(|a| a.value())
}

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.tag_name().name() == name)
}

fn on(n: Node, name: &str) -> bool {
    child(n, name).is_some_and(|c| !matches!(attr(c, "val"), Some("0" | "false" | "none")))
}

fn cut(out: &mut String) -> bool {
    if out.len() > MAX_HTML {
        out.push_str("<p class=\"cut\">The rest is cut: the file is too long to preview.</p>");
        return true;
    }
    false
}

fn runs(p: Node) -> String {
    let mut out = String::new();
    for r in p.descendants().filter(|n| n.tag_name().name() == "r") {
        let mut text = String::new();
        for c in r.children() {
            match c.tag_name().name() {
                "t" => text.push_str(&esc(c.text().unwrap_or_default())),
                "tab" => text.push(' '),
                "br" | "cr" => text.push_str("<br>"),
                _ => {}
            }
        }
        if text.is_empty() {
            continue;
        }
        let style = child(r, "rPr");
        let (b, i) = (style.is_some_and(|s| on(s, "b")), style.is_some_and(|s| on(s, "i")));
        let _ = write!(out, "{}{}{text}{}{}", if b { "<b>" } else { "" }, if i { "<i>" } else { "" }, if i { "</i>" } else { "" }, if b { "</b>" } else { "" });
    }
    out
}

fn docx(zip: &Zip) -> Option<String> {
    let xml = zip.text("word/document.xml")?;
    let doc = Document::parse(&xml).ok()?;
    let body = doc.descendants().find(|n| n.tag_name().name() == "body")?;
    let (mut out, mut list, mut rows) = (String::new(), false, 0);
    for n in body.children().filter(Node::is_element) {
        let item = n.tag_name().name() == "p" && child(n, "pPr").and_then(|s| child(s, "numPr")).is_some();
        if list && !item {
            out.push_str("</ul>");
            list = false;
        }
        match n.tag_name().name() {
            "p" => {
                let text = runs(n);
                let style = child(n, "pPr").and_then(|s| child(s, "pStyle")).and_then(|s| attr(s, "val")).unwrap_or_default().to_ascii_lowercase();
                let level = if style == "title" { Some(1) } else { style.strip_prefix("heading").and_then(|l| l.parse::<u8>().ok()).map(|l| l.clamp(1, 6)) };
                match (item, level) {
                    (true, _) => {
                        if !list {
                            out.push_str("<ul>");
                            list = true;
                        }
                        let _ = write!(out, "<li>{text}</li>");
                    }
                    (_, Some(l)) => _ = write!(out, "<h{l}>{text}</h{l}>"),
                    _ if text.is_empty() => {}
                    _ => _ = write!(out, "<p>{text}</p>"),
                }
            }
            "tbl" => {
                out.push_str("<table>");
                for tr in n.children().filter(|c| c.tag_name().name() == "tr") {
                    rows += 1;
                    if rows > ROWS {
                        break;
                    }
                    out.push_str("<tr>");
                    for tc in tr.children().filter(|c| c.tag_name().name() == "tc") {
                        let cell: Vec<String> = tc.children().filter(|c| c.tag_name().name() == "p").map(runs).collect();
                        let _ = write!(out, "<td>{}</td>", cell.join("<br>"));
                    }
                    out.push_str("</tr>");
                }
                out.push_str("</table>");
            }
            _ => {}
        }
        if rows > ROWS {
            let _ = write!(out, "<p class=\"cut\">Showing the first {ROWS} table rows.</p>");
            break;
        }
        if cut(&mut out) {
            break;
        }
    }
    if list {
        out.push_str("</ul>");
    }
    Some(out)
}

fn column(cell: &str) -> usize {
    cell.bytes().take_while(u8::is_ascii_alphabetic).fold(0, |v, c| v * 26 + (c.to_ascii_uppercase() - b'A' + 1) as usize).saturating_sub(1)
}

fn xlsx(zip: &Zip) -> Option<String> {
    let shared: Vec<String> = match zip.text("xl/sharedStrings.xml") {
        Some(xml) => {
            let doc = Document::parse(&xml).ok()?;
            doc.root_element().children().filter(|n| n.tag_name().name() == "si").map(|si| si.descendants().filter(|t| t.tag_name().name() == "t" && t.parent().is_none_or(|p| p.tag_name().name() != "rPh")).filter_map(|t| t.text()).collect()).collect()
        }
        None => Vec::new(),
    };
    let rels = zip.rels("xl/_rels/workbook.xml.rels", "xl/");
    let book = zip.text("xl/workbook.xml")?;
    let book = Document::parse(&book).ok()?;
    let (mut out, mut rows) = (String::new(), 0);
    for sheet in book.descendants().filter(|n| n.tag_name().name() == "sheet") {
        let Some(part) = rid(sheet).and_then(|id| rels.get(id)) else { continue };
        let Some(xml) = zip.text(part) else { continue };
        let Ok(doc) = Document::parse(&xml) else { continue };
        let _ = write!(out, "<h2 class=\"sheet\">{}</h2><table>", esc(attr(sheet, "name").unwrap_or("Sheet")));
        for row in doc.descendants().filter(|n| n.tag_name().name() == "row") {
            rows += 1;
            if rows > ROWS {
                break;
            }
            let mut cells: Vec<String> = Vec::new();
            for c in row.children().filter(|c| c.tag_name().name() == "c") {
                let at = attr(c, "r").map_or(cells.len(), column);
                if at >= COLUMNS {
                    continue;
                }
                let v = child(c, "v").and_then(|v| v.text()).unwrap_or_default();
                let text = match attr(c, "t") {
                    Some("s") => v.parse::<usize>().ok().and_then(|i| shared.get(i)).cloned().unwrap_or_default(),
                    Some("inlineStr") => child(c, "is").map(|is| is.descendants().filter(|t| t.tag_name().name() == "t").filter_map(|t| t.text()).collect()).unwrap_or_default(),
                    Some("b") => (if v == "1" { "TRUE" } else { "FALSE" }).into(),
                    _ => v.into(),
                };
                if cells.len() <= at {
                    cells.resize(at + 1, String::new());
                }
                cells[at] = esc(&text);
            }
            let _ = write!(out, "<tr>{}</tr>", cells.iter().map(|c| format!("<td>{c}</td>")).collect::<String>());
        }
        out.push_str("</table>");
        if rows > ROWS {
            let _ = write!(out, "<p class=\"cut\">Showing the first {ROWS} rows.</p>");
            break;
        }
        if cut(&mut out) {
            break;
        }
    }
    Some(out)
}

fn pptx(zip: &Zip) -> Option<String> {
    let rels = zip.rels("ppt/_rels/presentation.xml.rels", "ppt/");
    let deck = zip.text("ppt/presentation.xml")?;
    let deck = Document::parse(&deck).ok()?;
    let slides: Vec<&String> = deck.descendants().filter(|n| n.tag_name().name() == "sldId").filter_map(|n| rid(n).and_then(|id| rels.get(id))).collect();
    let mut out = String::new();
    for (i, part) in slides.into_iter().enumerate() {
        let Some(xml) = zip.text(part) else { continue };
        let Ok(doc) = Document::parse(&xml) else { continue };
        let _ = write!(out, "<section><p class=\"n\">Slide {}</p>", i + 1);
        for p in doc.descendants().filter(|n| n.tag_name().name() == "p") {
            let text: String = p.descendants().filter(|t| t.tag_name().name() == "t").filter_map(|t| t.text()).collect();
            if !text.trim().is_empty() {
                let _ = write!(out, "<p>{}</p>", esc(&text));
            }
        }
        out.push_str("</section>");
        if i + 1 >= ROWS || cut(&mut out) {
            break;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip(files: &[(&str, &str)], deflate: &str) -> Vec<u8> {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (name, text) in files {
            let packed = if *name == deflate { miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 6) } else { text.as_bytes().to_vec() };
            let method: u16 = if *name == deflate { 8 } else { 0 };
            let head = |sig: &[u8], central: bool| {
                let mut h = sig.to_vec();
                if central {
                    h.extend(20u16.to_le_bytes());
                }
                h.extend(20u16.to_le_bytes());
                h.extend(0u16.to_le_bytes());
                h.extend(method.to_le_bytes());
                h.extend([0u8; 8]);
                h.extend((packed.len() as u32).to_le_bytes());
                h.extend((text.len() as u32).to_le_bytes());
                h.extend((name.len() as u16).to_le_bytes());
                h.extend(0u16.to_le_bytes());
                h
            };
            let offset = out.len() as u32;
            out.extend(head(&[0x50, 0x4b, 3, 4], false));
            out.extend(name.as_bytes());
            out.extend(&packed);
            dir.extend(head(&[0x50, 0x4b, 1, 2], true));
            dir.extend([0u8; 10]);
            dir.extend(offset.to_le_bytes());
            dir.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        let n = files.len() as u16;
        out.extend(&dir);
        out.extend([0x50, 0x4b, 5, 6, 0, 0, 0, 0]);
        out.extend(n.to_le_bytes());
        out.extend(n.to_le_bytes());
        out.extend((dir.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out
    }

    const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    const R: &str = "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

    #[test]
    fn a_docx_becomes_headings_paragraphs_lists_and_tables() {
        let doc = format!(
            "<w:document {W}><w:body>\
             <w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t>Plan</w:t></w:r></w:p>\
             <w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Bold</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t xml:space=\"preserve\"> and &lt;script&gt;</w:t></w:r></w:p>\
             <w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/></w:numPr></w:pPr><w:r><w:t>one</w:t></w:r></w:p>\
             <w:p><w:pPr><w:numPr/></w:pPr><w:r><w:t>two</w:t></w:r></w:p>\
             <w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>\
             </w:body></w:document>"
        );
        let data = zip(&[("[Content_Types].xml", "<Types/>"), ("word/document.xml", &doc)], "word/document.xml");
        let html = docx(&Zip::open(&data).unwrap()).unwrap();
        assert_eq!(html, "<h1>Plan</h1><p><b>Bold</b><i> and &lt;script&gt;</i></p><ul><li>one</li><li>two</li></ul><table><tr><td>a</td><td>b</td></tr></table>");
    }

    #[test]
    fn an_xlsx_becomes_one_table_per_sheet_with_shared_strings() {
        let book = format!("<workbook {R}><sheets><sheet name=\"Q1 &amp; Q2\" sheetId=\"1\" r:id=\"rId1\"/><sheet name=\"Empty\" sheetId=\"2\" r:id=\"rId2\"/></sheets></workbook>");
        let rels = "<Relationships><Relationship Id=\"rId1\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Target=\"/xl/worksheets/sheet2.xml\"/></Relationships>";
        let strings = "<sst><si><t>Name</t></si><si><r><t>Ri</t></r><r><t>ch</t></r></si></sst>";
        let sheet = "<worksheet><sheetData><row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"C1\"><v>42</v></c></row><row r=\"2\"><c r=\"A2\" t=\"s\"><v>1</v></c><c r=\"B2\" t=\"inlineStr\"><is><t>&lt;b&gt;</t></is></c><c r=\"C2\" t=\"b\"><v>1</v></c></row></sheetData></worksheet>";
        let data = zip(&[("xl/workbook.xml", &book), ("xl/_rels/workbook.xml.rels", rels), ("xl/sharedStrings.xml", strings), ("xl/worksheets/sheet1.xml", sheet), ("xl/worksheets/sheet2.xml", "<worksheet><sheetData/></worksheet>")], "xl/worksheets/sheet1.xml");
        let html = xlsx(&Zip::open(&data).unwrap()).unwrap();
        assert_eq!(html, "<h2 class=\"sheet\">Q1 &amp; Q2</h2><table><tr><td>Name</td><td></td><td>42</td></tr><tr><td>Rich</td><td>&lt;b&gt;</td><td>TRUE</td></tr></table><h2 class=\"sheet\">Empty</h2><table></table>");
    }

    #[test]
    fn a_pptx_becomes_one_block_per_slide_in_deck_order() {
        let a = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
        let deck = format!("<p:presentation {a} {R}><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId3\"/><p:sldId id=\"257\" r:id=\"rId2\"/></p:sldIdLst></p:presentation>");
        let rels = "<Relationships><Relationship Id=\"rId2\" Target=\"slides/slide1.xml\"/><Relationship Id=\"rId3\" Target=\"slides/slide2.xml\"/></Relationships>";
        let slide = |t: &str| format!("<p:sld {a}><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>{t}</a:t></a:r><a:r><a:t>!</a:t></a:r></a:p><a:p/></p:txBody></p:sp></p:spTree></p:cSld></p:sld>");
        let (one, two) = (slide("Second"), slide("First &amp; best"));
        let data = zip(&[("ppt/presentation.xml", &deck), ("ppt/_rels/presentation.xml.rels", rels), ("ppt/slides/slide1.xml", &one), ("ppt/slides/slide2.xml", &two)], "ppt/slides/slide2.xml");
        let html = pptx(&Zip::open(&data).unwrap()).unwrap();
        assert_eq!(html, "<section><p class=\"n\">Slide 1</p><p>First &amp; best!</p></section><section><p class=\"n\">Slide 2</p><p>Second!</p></section>");
    }

    #[test]
    fn long_sheets_stop_at_the_row_cap() {
        let book = format!("<workbook {R}><sheets><sheet name=\"S\" r:id=\"rId1\"/></sheets></workbook>");
        let rels = "<Relationships><Relationship Id=\"rId1\" Target=\"worksheets/sheet1.xml\"/></Relationships>";
        let sheet = format!("<worksheet><sheetData>{}</sheetData></worksheet>", "<row><c><v>1</v></c></row>".repeat(ROWS + 50));
        let data = zip(&[("xl/workbook.xml", &book), ("xl/_rels/workbook.xml.rels", rels), ("xl/worksheets/sheet1.xml", &sheet)], "xl/worksheets/sheet1.xml");
        let html = xlsx(&Zip::open(&data).unwrap()).unwrap();
        assert_eq!(html.matches("<tr>").count(), ROWS);
        assert!(html.ends_with("Showing the first 2000 rows.</p>"));
    }

    #[test]
    fn text_files_become_pages_with_markdown_formatted_and_code_marked_at_its_line() {
        let dir = std::env::temp_dir().join(format!("nova-text-page-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let made = |name: &str, data: &[u8], line: u32| {
            std::fs::write(dir.join(name), data).unwrap();
            convert(&dir.join(name), line)
        };
        let md = made("a.md", b"# Eco\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n> [!TIP]\n> Small\n", 0).unwrap();
        assert!(md.contains("<h1>Eco</h1>") && md.contains("<td>2</td>") && md.contains("default-src 'none'"), "{md}");
        assert!(md.contains("<blockquote class=\"markdown-alert-tip\">") && !md.contains("[!TIP]"), "{md}");
        let base = md.split("<base href=\"").nth(1).and_then(|b| b.split('"').next()).unwrap();
        assert_eq!(linked(&format!("{base}b%20c.md#top")), Some(PathBuf::from(dir.join("b c.md").to_string_lossy().replace('\\', if cfg!(windows) { "/" } else { "\\" }))));
        assert_eq!(linked("https://example.com/a.md"), None);
        for share in ["///host/share/a.md", "%5C%5Chost%5Cshare%5Ca.md"] {
            assert_eq!(linked(&format!("{LINKED}{share}")).is_none(), cfg!(windows), "{share}");
        }
        let md = made("b.md", b"Hi <MeTa http-equiv=refresh content='0;url=https://x.dev'> there\n\n<div>\n<meta http-equiv=\"refresh\" content=\"0;url=//host/a\">\n<b>kept</b>\n</div>\n", 0).unwrap();
        assert!(md.contains("&lt;MeTa http") && md.contains("&lt;meta http") && md.contains("<b>kept</b>"), "{md}");
        assert_eq!(md.to_ascii_lowercase().matches("<meta").count(), 2, "only the page's own: {md}");
        let rs = made("a.rs", b"fn a() {}\r\nlet x = \"<b>\";\n", 2).unwrap();
        assert!(rs.contains("<div><i>1</i><b class=\"k\">fn</b>"), "{rs}");
        assert!(rs.contains("autofocus><i>2</i><b class=\"k\">let</b>") && rs.contains("&lt;b&gt;") && !rs.contains('\r'), "{rs}");
        assert_eq!(rs.matches("autofocus").count(), 1);
        assert_eq!(made("a.bin", &[1, 0, 2], 0), Err("a.bin is not a text file".into()));
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_converted_page_allows_no_scripts() {
        let html = page("a<b>.docx", "<p>x</p>");
        assert!(html.contains("content=\"default-src 'none'; style-src 'unsafe-inline'\""));
        assert!(html.contains("<title>a&lt;b&gt;.docx</title>"));
        assert!(Zip::open(b"not a zip").is_none());
    }

    #[test]
    fn deliverables_are_found_in_shell_commands() {
        let said = mentioned("python make.py --out \"C:\\My Docs\\Q3 report.docx\" && cp a.xlsx b.XLSX; echo <p> > page.html; ls *.pdf; cat notes.htmlx; open('deck one.pptx','wb')");
        assert_eq!(said, ["C:\\My Docs\\Q3 report.docx", "a.xlsx", "b.XLSX", "page.html", "deck one.pptx"]);
        assert_eq!(mentioned("pandoc -o=out/site.htm in.md"), ["out/site.htm"]);
    }

    #[test]
    fn file_urls_escape_spaces_and_keep_drive_letters() {
        assert_eq!(file_url(Path::new("/tmp/a b/r#1.pdf")), "file:///tmp/a%20b/r%231.pdf");
        assert_eq!(file_url(Path::new("C:\\Work\\é.html")), "file:///C:/Work/%C3%A9.html");
        assert_eq!(kind("x/Report.PDF"), Some("pdf"));
        assert_eq!(kind("x/notes.md"), None);
        let shown = |name: &str, size: u64| shows(Path::new(name), size);
        assert_eq!([shown("a.docx", 9), shown("a.pdf", MAX_FILE + 1), shown("a.docx", MAX_FILE + 1)], [cfg!(windows), cfg!(windows), false], "a file Nova cannot show opens in its own app");
    }
}
