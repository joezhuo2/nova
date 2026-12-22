use std::io::Write as _;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub at: u64,
    pub provider: String,
    pub model: String,
    pub kind: String,
    pub result: String,
}

pub fn path() -> Option<PathBuf> {
    crate::config::dir().filter(|_| !cfg!(test)).map(|d| d.join("outcomes.log"))
}

pub fn line(o: &Outcome) -> String {
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    format!("{}\t{}\t{}\t{}\t{}\n", o.at, clean(&o.provider), clean(&o.model), clean(&o.kind), clean(&o.result))
}

pub fn parse(text: &str) -> Vec<Outcome> {
    let one = |l: &str| {
        let f: Vec<&str> = l.split('\t').collect();
        let [at, provider, model, kind, result] = f.as_slice() else { return None };
        Some(Outcome { at: at.parse().ok()?, provider: provider.to_string(), model: model.to_string(), kind: kind.to_string(), result: result.to_string() })
    };
    text.lines().filter_map(one).collect()
}

pub fn of(model: &str, kind: &str, result: &str, at: u64) -> Outcome {
    let provider = if crate::local::is(model) { crate::local::ID } else { crate::agents::acp::provider(model).map_or("claude", |p| p.0.id) };
    Outcome { at, provider: provider.into(), model: model.into(), kind: kind.into(), result: result.into() }
}

pub fn record(model: &str, kind: &str, results: &[&str]) {
    let Some(path) = path().filter(|_| !crate::config::DEMO.load(std::sync::atomic::Ordering::Relaxed) && !results.is_empty()) else { return };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let text: String = results.iter().map(|r| line(&of(model, kind, r, now))).collect();
    std::thread::spawn(move || {
        _ = path.parent().map(std::fs::create_dir_all);
        _ = std::fs::OpenOptions::new().create(true).append(true).open(&path).and_then(|mut f| f.write_all(text.as_bytes()));
    });
}

pub fn demo(now: u64) -> Vec<Outcome> {
    let mut out = Vec::new();
    for (i, (model, kind, result)) in [("claude-opus-5-5", "ci", "pass"), ("claude-opus-5-5", "ci", "fail"), ("claude-sonnet-5-5", "ci", "pass"), ("claude-opus-5-5", "ci", "pass")].into_iter().enumerate() {
        out.push(of(model, kind, "sent", now - 86_400 * (i as u64 * 3 + 1)));
        out.push(of(model, kind, result, now - 86_400 * (i as u64 * 3 + 1) + 900));
    }
    for i in 0..23u64 {
        let model = ["claude-opus-5-5", "codex:gpt-6.2-astra", "gemini:gemini-3.8-flash"][(i % 3) as usize];
        out.push(of(model, "hunk", if i % 5 == 0 { "reject" } else { "accept" }, now - 3_600 * (i * 9 + 1)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcomes_round_trip_one_line_each_and_skip_broken_lines() {
        let list = vec![of("claude-opus-5-5", "ci", "pass", 10), of("kiro:claude\tx", "hunk", "reject", 20)];
        let text: String = list.iter().map(line).collect();
        assert_eq!(text.lines().count(), 2);
        let back = parse(&format!("{text}garbage\n5\tclaude\n"));
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].provider.as_str(), back[1].provider.as_str(), back[1].model.as_str()), ("claude", "kiro", "kiro:claude x"));
        assert_eq!(back[0], list[0]);
    }
}
