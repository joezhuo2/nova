fn main() {
    println!("cargo:rerun-if-changed=assets/nova.ico");
    println!("cargo:rerun-if-changed=src");
    let mut words = std::collections::BTreeSet::new();
    literals(std::path::Path::new("src"), &mut words);
    let words = words.into_iter().collect::<Vec<_>>().join("\n");
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("words.txt"), words).expect("write words.txt");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/nova.ico").set("FileDescription", "Nova").set("ProductName", "Nova");
        res.compile().expect("embed assets/nova.ico");
    }
}

fn literals(dir: &std::path::Path, out: &mut std::collections::BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).expect("read src").flatten() {
        let path = entry.path();
        if path.file_stem().is_some_and(|s| s == "tests") {
            continue;
        }
        if path.is_dir() {
            literals(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") && !matches!(entry.file_name().to_str(), Some("demo.rs" | "fake.rs" | "privacy.rs")) {
            let text = std::fs::read_to_string(&path).expect("read a source file").replace("\r\n", "\n");
            strings(text.split("\n#[cfg(test)]\nmod tests").next().unwrap_or_default(), out);
        }
    }
}

fn strings(code: &str, out: &mut std::collections::BTreeSet<String>) {
    let mut rest = code;
    while let Some(at) = rest.find(['"', '\'', '/']) {
        let (before, from) = rest.split_at(at);
        let hashes = before.len() - before.trim_end_matches('#').len();
        let raw = before[..before.len() - hashes].ends_with('r');
        if from.starts_with("//") {
            rest = from.split_once('\n').map_or("", |s| s.1);
        } else if from.starts_with('"') {
            let body = &from[1..];
            let end = if raw {
                body.find(&format!("\"{}", "#".repeat(hashes))).unwrap_or(body.len())
            } else {
                let mut escaped = false;
                body.find(|c| {
                    let end = c == '"' && !escaped;
                    escaped = c == '\\' && !escaped;
                    end
                }).unwrap_or(body.len())
            };
            let said = body[..end].replace("\\n", "\n").replace("\\t", "\n");
            let mut depth = 0;
            let said: String = said.chars().map(|c| {
                depth += i32::from(c == '{') - i32::from(c == '}');
                if depth > 0 || c == '}' { '\n' } else { c }
            }).collect();
            out.extend(said.lines().map(str::trim).filter(|l| l.contains(char::is_alphabetic)).map(String::from));
            rest = body.get(end + 1..).unwrap_or_default();
        } else {
            let mut chars = from.char_indices().skip(1);
            let escaped = chars.next().is_some_and(|c| c.1 == '\\');
            let closing = if escaped { from.get(3..).and_then(|r| r.find('\'')).map(|i| i + 3) } else { chars.next().filter(|c| c.1 == '\'').map(|c| c.0) };
            let skip = closing.filter(|_| !from.starts_with('/')).map_or(1, |i| i + 1);
            rest = &from[skip..];
        }
    }
}
