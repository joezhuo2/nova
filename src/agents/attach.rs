use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const IMAGE_BYTES: u64 = 5 * 1024 * 1024 / 4 * 3;
const IMAGE_SIDE: u32 = 2000;
const IMAGES: usize = 20;
const PDF_BYTES: u64 = 5 * 1024 * 1024 / 4 * 3;
const PDF_PAGES: usize = 100;
const TOTAL_BYTES: u64 = 8 * 1024 * 1024 / 4 * 3;

pub const QUOTED: &str = "nova_quoted";

pub fn expand(mut line: Value) -> Value {
    if line.as_object_mut().is_some_and(|l| l.remove(QUOTED).is_some()) {
        return line;
    }
    if let Some(text) = line["message"]["content"].as_str().filter(|_| line["type"] == "user").map(str::to_owned) {
        line["message"]["content"] = content(&text);
    }
    line
}

pub fn content(text: &str) -> Value {
    let mut blocks = vec![json!({"type": "text", "text": text})];
    let (mut images, mut total) = (0, 0);
    let typed = crate::lessons::typed(text);
    let typed = super::handoff::handed(typed).map_or(typed, |h| h.1);
    let (words, notes) = crate::marks::split(typed, &[]);
    let ours: Vec<&str> = words.lines().filter(|l| !l.trim_start().starts_with('>')).collect();
    for path in paths(&ours.join("\n")).into_iter().chain(notes.into_iter().filter_map(|m| m.picture)) {
        let Some(size) = std::fs::metadata(&path).ok().filter(|m| m.is_file()).map(|m| m.len()) else { continue };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        let pdf = ext == "pdf";
        if size > if pdf { PDF_BYTES } else { IMAGE_BYTES } || total + size > TOTAL_BYTES || (!pdf && images >= IMAGES) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let block = if pdf { document(&bytes) } else { image(&bytes) };
        if let Some(block) = block {
            images += !pdf as usize;
            total += size;
            blocks.push(block);
        }
    }
    if blocks.len() == 1 { text.into() } else { Value::Array(blocks) }
}

fn paths(text: &str) -> Vec<PathBuf> {
    let (mut out, mut rest) = (Vec::<PathBuf>::new(), text.trim_start());
    while !rest.is_empty() {
        let (token, next) = match rest.strip_prefix('"').and_then(|r| r.find('"').map(|j| (&r[..j], &r[j + 1..]))) {
            Some(quoted) => quoted,
            None => rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len())),
        };
        let p = Path::new(token);
        let wanted = p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["png", "jpg", "jpeg", "gif", "webp", "pdf"].iter().any(|x| e.eq_ignore_ascii_case(x)));
        if p.is_absolute() && wanted && !out.iter().any(|o| o == p) {
            out.push(p.to_path_buf());
        }
        rest = next.trim_start();
    }
    out
}

fn image(bytes: &[u8]) -> Option<Value> {
    let media = match image::guess_format(bytes).ok()? {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::Gif => "image/gif",
        image::ImageFormat::WebP => "image/webp",
        _ => return None,
    };
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()?;
    (w <= IMAGE_SIDE && h <= IMAGE_SIDE).then(|| json!({"type": "image", "source": {"type": "base64", "media_type": media, "data": base64(bytes)}}))
}

fn document(bytes: &[u8]) -> Option<Value> {
    (bytes.starts_with(b"%PDF") && pages(bytes).is_some_and(|n| n <= PDF_PAGES)).then(|| json!({"type": "document", "source": {"type": "base64", "media_type": "application/pdf", "data": base64(bytes)}}))
}

fn pages(bytes: &[u8]) -> Option<usize> {
    let after = |key: &'static [u8]| {
        (0..bytes.len()).filter(move |&i| bytes[i..].starts_with(key)).map(move |i| {
            let rest = &bytes[i + key.len()..];
            &rest[rest.iter().take_while(|b| b.is_ascii_whitespace()).count()..]
        })
    };
    let objects = after(b"/Type").filter(|r| r.starts_with(b"/Page") && r.get(5).is_none_or(|b| !b.is_ascii_alphanumeric())).count();
    let count = after(b"/Count").filter_map(|r| std::str::from_utf8(&r[..r.iter().take_while(|b| b.is_ascii_digit()).count()]).ok()?.parse::<usize>().ok()).max();
    let packed = bytes.windows(7).any(|w| w == b"/ObjStm");
    match count {
        Some(n) => Some(n.max(objects)),
        None => (objects > 0 && !packed).then_some(objects),
    }
}

pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

pub fn shots_dir() -> PathBuf {
    if cfg!(test) { std::env::temp_dir().join("nova") } else { crate::config::cache_dir() }.join("shots")
}

/// A picture a tool sent back as base64, written once to Nova's cache folder so a chat can show it.
pub fn keep(data: &str, mime: &str) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let ext = ["png", "jpeg", "gif", "webp"].into_iter().find(|e| mime.strip_prefix("image/") == Some(e))?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut hasher);
    let path = shots_dir().join(format!("{:016x}.{ext}", hasher.finish()));
    if !path.exists() {
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(&path, super::acp::unbase64(data)).ok()?;
    }
    Some(path)
}

/// Drops kept pictures older than `days`; a chat that is opened again writes its own back.
pub fn sweep(days: u64) {
    let old = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > days * 86_400);
    std::fs::read_dir(shots_dir()).into_iter().flatten().flatten().filter(old).for_each(|e| _ = std::fs::remove_file(e.path()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(dir: &Path, name: &str, (w, h): (u32, u32)) -> PathBuf {
        let path = dir.join(name);
        image::RgbaImage::new(w, h).save(&path).unwrap();
        path
    }

    fn quoted(p: &Path) -> String {
        format!("\"{}\"", p.display())
    }

    #[test]
    fn base64_pads() {
        assert_eq!([base64(b""), base64(b"f"), base64(b"fo"), base64(b"foo"), base64(b"foob")], ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
    }

    #[test]
    fn images_and_pdfs_become_blocks_and_keep_their_paths() {
        let dir = std::env::temp_dir().join(format!("nova-attach-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shot = png(&dir, "a shot.png", (4, 4));
        let pdf = dir.join("doc.pdf");
        std::fs::write(&pdf, b"%PDF-1.4\n1 0 obj << /Type /Pages /Count 1 >> endobj\n2 0 obj << /Type /Page >> endobj\n%%EOF").unwrap();
        let text = format!("look {} and {} {}", quoted(&shot), quoted(&pdf), quoted(&shot));
        let v = content(&text);
        assert_eq!(v[0], json!({"type": "text", "text": text}), "the path stays in the text so the agent can open the file");
        assert_eq!(v.as_array().unwrap().len(), 3, "a path given twice is sent once");
        assert_eq!((v[1]["type"].as_str(), v[1]["source"]["media_type"].as_str()), (Some("image"), Some("image/png")));
        assert_eq!(v[1]["source"]["data"], base64(&std::fs::read(&shot).unwrap()));
        assert_eq!((v[2]["type"].as_str(), v[2]["source"]["media_type"].as_str()), (Some("document"), Some("application/pdf")));
        assert_eq!(content("no files here"), json!("no files here"));
        let outside = format!("look\n> see {} and\n> {}", quoted(&shot), pdf.display());
        assert_eq!(content(&outside), json!(outside), "quoted text from outside never attaches a file");
        let ask = |text: &str| crate::review::prompt(&crate::review::Pull { title: text.into(), body: text.into(), files: vec![crate::review::File { path: text.into(), ..Default::default() }], ..Default::default() });
        let comment = |text: &str| crate::pr::review_prompt(1, &[crate::pr::Comment { id: "1".into(), path: text.into(), line: None, author: "sam".into(), text: text.into(), mine: false }]);
        for path in [quoted(&shot), format!("a {} b", pdf.display()), format!("a\n{}", quoted(&shot))] {
            assert!(content(&ask(&path)).is_string() && content(&comment(&path)).is_string(), "{path}");
        }
        let line = |content: Value| json!({"type": "user", "message": {"role": "user", "content": content}});
        assert_eq!(expand(line(json!(text))), line(v), "a prompt reads its files where it is written to the agent");
        let answer = json!({"type": "control_response", "response": {"message": {"content": text}}});
        assert_eq!(expand(answer.clone()), answer);

        let big = png(&dir, "wide.png", (IMAGE_SIDE + 1, 1));
        let heavy = dir.join("heavy.png");
        let mut bytes = std::fs::read(&shot).unwrap();
        bytes.resize(IMAGE_BYTES as usize + 1, 0);
        std::fs::write(&heavy, bytes).unwrap();
        let fake = dir.join("fake.png");
        std::fs::write(&fake, b"not an image").unwrap();
        let long = dir.join("long.pdf");
        std::fs::write(&long, format!("%PDF-1.4\n{}", "<< /Type /Page >>\n".repeat(PDF_PAGES + 1))).unwrap();
        let thick = dir.join("thick.pdf");
        let mut bytes = b"%PDF-1.4\n<< /Type /Page >>\n".to_vec();
        bytes.resize(PDF_BYTES as usize + 1, b' ');
        std::fs::write(&thick, bytes).unwrap();
        let text = format!("{} {} {} {} {} {}", quoted(&big), quoted(&heavy), quoted(&fake), quoted(&long), quoted(&thick), quoted(&dir.join("gone.png")));
        assert_eq!(content(&text), json!(text), "oversized, broken and missing files go as paths only");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_what_the_user_wrote_brings_files_along() {
        let dir = std::env::temp_dir().join(format!("nova-quoted-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (png(&dir, "a.png", (2, 2)), png(&dir, "b.png", (2, 2)));
        let line = |text: &str| json!({"type": "user", "message": {"role": "user", "content": text}});
        let text = format!("See {}", a.display());
        assert_eq!(expand(line(&text))["message"]["content"].as_array().map(Vec::len), Some(2));
        let mut quoted = line(&text);
        quoted[QUOTED] = true.into();
        assert_eq!(expand(quoted), line(&text), "what Nova or an agent wrote goes as text, and the mark stays here");
        let carried = crate::agents::handoff::carried("T", "Claude", "stopped", &[(true, "hi"), (false, &text)], &format!("Now {}", b.display()));
        let blocks = expand(line(&carried));
        assert_eq!(blocks["message"]["content"].as_array().map(Vec::len), Some(2), "of a carried chat only the new message counts");
        assert_eq!(expand(line(&format!("hi\n\n<nova-lessons>\n- {}\n</nova-lessons>", a.display())))["message"]["content"].as_array(), None);
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_page_can_not_attach_a_file_through_a_note() {
        let dir = std::env::temp_dir().join(format!("nova-note-attach-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let [secret, crop] = ["secret.png", "crop.png"].map(|n| dir.join(n));
        for (p, side) in [(&secret, 2), (&crop, 3)] {
            image::RgbaImage::new(side, side).save(p).unwrap();
        }
        let page = [format!("Text: {}", secret.display()), format!("Text: {}", json!(secret))];
        let note = crate::marks::Mark { id: "a".into(), note: "smaller".into(), lines: page.to_vec(), picture: Some(crop.clone()), ..Default::default() };
        let text = crate::marks::join("fix this", &[note], Path::new("/work"));
        let blocks = content(&text);
        assert_eq!((blocks.as_array().unwrap().len(), blocks[1]["source"]["data"].as_str()), (2, Some(base64(&std::fs::read(&crop).unwrap()).as_str())), "only the picture Nova took");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_page_count_hidden_in_object_streams_is_unknown() {
        assert_eq!(pages(b"%PDF-1.4 << /Type /Pages /Kids [2 0 R] /Count 1 >> << /Type /Page >>"), Some(1));
        assert_eq!(pages(b"%PDF-1.4 << /Type /Page >> << /Type /Page>> << /Type /PageLabel >>"), Some(2));
        assert_eq!(pages(b"%PDF-1.5 << /Type /ObjStm /N 400 /First 9 /Filter /FlateDecode >> stream x endstream"), None);
        assert_eq!(pages(b"%PDF-1.5 << /Type /ObjStm >> << /Type /Page >>"), None, "a page outside the streams says nothing about the rest");
        assert_eq!(pages(b"%PDF-1.5 << /Type /ObjStm >> << /Type /Pages /Count 400 >>"), Some(400));
        assert_eq!(pages(b"%PDF-1.4 no pages at all"), None);
    }
}
