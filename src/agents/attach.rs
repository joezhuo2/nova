use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const IMAGE_BYTES: u64 = 5 * 1024 * 1024 / 4 * 3;
const IMAGE_SIDE: u32 = 8000;
const IMAGES: usize = 20;
const PDF_PAGES: usize = 100;
const TOTAL_BYTES: u64 = 30 * 1024 * 1024 / 4 * 3;

pub fn content(text: &str) -> Value {
    let mut blocks = vec![json!({"type": "text", "text": text})];
    let (mut images, mut total) = (0, 0);
    for path in paths(text) {
        let Some(size) = std::fs::metadata(&path).ok().filter(|m| m.is_file()).map(|m| m.len()) else { continue };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        let pdf = ext == "pdf";
        if size > if pdf { TOTAL_BYTES } else { IMAGE_BYTES } || total + size > TOTAL_BYTES || (!pdf && images >= IMAGES) {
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
    (bytes.starts_with(b"%PDF") && pages(bytes) <= PDF_PAGES).then(|| json!({"type": "document", "source": {"type": "base64", "media_type": "application/pdf", "data": base64(bytes)}}))
}

fn pages(bytes: &[u8]) -> usize {
    (0..bytes.len())
        .filter(|&i| bytes[i..].starts_with(b"/Type"))
        .filter(|&i| {
            let rest = &bytes[i + 5..];
            let rest = &rest[rest.iter().take_while(|b| b.is_ascii_whitespace()).count()..];
            rest.starts_with(b"/Page") && rest.get(5).is_none_or(|b| !b.is_ascii_alphanumeric())
        })
        .count()
}

fn base64(bytes: &[u8]) -> String {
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

        let big = png(&dir, "wide.png", (IMAGE_SIDE + 1, 1));
        let heavy = dir.join("heavy.png");
        let mut bytes = std::fs::read(&shot).unwrap();
        bytes.resize(IMAGE_BYTES as usize + 1, 0);
        std::fs::write(&heavy, bytes).unwrap();
        let fake = dir.join("fake.png");
        std::fs::write(&fake, b"not an image").unwrap();
        let long = dir.join("long.pdf");
        std::fs::write(&long, format!("%PDF-1.4\n{}", "<< /Type /Page >>\n".repeat(PDF_PAGES + 1))).unwrap();
        let text = format!("{} {} {} {} {}", quoted(&big), quoted(&heavy), quoted(&fake), quoted(&long), quoted(&dir.join("gone.png")));
        assert_eq!(content(&text), json!(text), "oversized, broken and missing files go as paths only");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
