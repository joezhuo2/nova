use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

const BASE: &str = "https://huggingface.co/minishlab/potion-base-8M/resolve/bf8b056651a2c21b8d2565580b8569da283cab23/";
const FILES: [(&str, u64, &str); 2] = [
    ("tokenizer.json", 683_666, "e67e803f624fb4d67dea1c730d06e1067e1b14d830e2c2202569e3ef0f70bb50"),
    ("model.safetensors", 30_236_760, "f65d0f325faadc1e121c319e2faa41170d3fa07d8c89abd48ca5358d9a223de2"),
];
pub const NEAR: f32 = 0.35;
pub const MEGABYTES: u64 = 31;
const WORD: usize = 100;
const TOKENS: usize = 512;
const THREADS: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Off,
    Getting(u64),
    On,
    Failed(String),
}

static FETCH: Mutex<Option<Result<u64, String>>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);

fn fetch() -> MutexGuard<'static, Option<Result<u64, String>>> {
    FETCH.lock().unwrap_or_else(|e| e.into_inner())
}

fn home() -> Option<PathBuf> {
    crate::config::dir().filter(|_| !cfg!(test)).map(|d| d.join("meaning"))
}

fn whole(dir: &Path) -> bool {
    FILES.iter().all(|f| std::fs::metadata(dir.join(f.0)).is_ok_and(|m| m.len() == f.1))
}

pub fn state() -> State {
    match &*fetch() {
        Some(Ok(share)) => State::Getting(*share),
        _ if home().is_some_and(|d| whole(&d)) => State::On,
        Some(Err(e)) => State::Failed(e.clone()),
        None => State::Off,
    }
}

pub fn download() {
    let mut now = fetch();
    if matches!(*now, Some(Ok(_))) {
        return;
    }
    if crate::config::DEMO.load(Ordering::Relaxed) || cfg!(test) {
        *now = Some(Err("The demo downloads nothing".into()));
        return;
    }
    *now = Some(Ok(0));
    drop(now);
    CANCEL.store(false, Ordering::Relaxed);
    std::thread::spawn(|| {
        let done = home().ok_or_else(|| crate::config::DIR_UNSET.to_string()).and_then(|d| get(&d));
        *fetch() = done.err().filter(|e| !e.is_empty()).map(Err);
    });
}

pub fn cancel() {
    CANCEL.store(true, Ordering::Relaxed);
}

pub fn remove() -> Result<(), String> {
    *fetch() = None;
    match home().map(std::fs::remove_dir_all) {
        Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Could not remove the search model: {e}")),
        _ => Ok(()),
    }
}

fn get(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not make {}: {e}", crate::privacy::place(dir)))?;
    let (total, mut before) = (FILES.iter().map(|f| f.1).sum::<u64>(), 0);
    for (name, size, sum) in FILES {
        let (part, to) = (dir.join(format!("{name}.part")), dir.join(name));
        let failed = |why: &str| {
            _ = std::fs::remove_file(&part);
            Err(why.to_string())
        };
        let Some(mut child) = crate::update::fetching(&format!("{BASE}{name}"), &part, size) else {
            return failed("Nova could not start curl to download the search model");
        };
        let ok = loop {
            if CANCEL.load(Ordering::Relaxed) {
                _ = child.kill();
                _ = child.wait();
                return failed("");
            }
            match child.try_wait() {
                Ok(Some(s)) => break s.success(),
                Ok(None) => std::thread::sleep(Duration::from_millis(200)),
                Err(_) => break false,
            }
            let got = before + std::fs::metadata(&part).map_or(0, |m| m.len());
            *fetch() = Some(Ok((got * 100 / total).min(99)));
        };
        if !ok {
            return failed("The search model did not download: check your connection and try again");
        }
        if !std::fs::read(&part).is_ok_and(|b| b.len() as u64 == size && crate::agents::undo::sha256(&b) == sum) {
            return failed("The downloaded search model is not the file Nova expects, so it was deleted: try again");
        }
        if let Err(e) = std::fs::rename(&part, &to) {
            return failed(&format!("Could not save the search model: {e}"));
        }
        before += size;
    }
    Ok(())
}

pub fn rank(query: &str, texts: &[String]) -> Option<Vec<f32>> {
    rank_in(&home().filter(|d| whole(d))?, query, texts)
}

fn rank_in(dir: &Path, query: &str, texts: &[String]) -> Option<Vec<f32>> {
    let model = Model::parse(std::fs::read(dir.join(FILES[1].0)).ok()?, &std::fs::read(dir.join(FILES[0].0)).ok()?)?;
    let asked = model.embed(query, &mut HashMap::new());
    let near = |some: &[String]| {
        let mut seen = HashMap::new();
        some.iter().map(|t| model.embed(t, &mut seen).iter().zip(&asked).map(|(a, b)| a * b).sum()).collect::<Vec<f32>>()
    };
    let share = texts.len().div_ceil(THREADS).max(200);
    Some(std::thread::scope(|s| {
        let parts: Vec<_> = texts.chunks(share).map(|some| s.spawn(|| near(some))).collect();
        parts.into_iter().flat_map(|p| p.join().unwrap_or_default()).collect()
    }))
}

struct Model {
    data: Vec<f32>,
    rows: usize,
    dim: usize,
    vocab: Value,
    unknown: u64,
}

impl Model {
    fn parse(data: Vec<u8>, tokenizer: &[u8]) -> Option<Model> {
        let head = usize::try_from(u64::from_le_bytes(data.get(..8)?.try_into().ok()?)).ok()?;
        let body = head.checked_add(8)?;
        let v: Value = serde_json::from_slice(data.get(8..body)?).ok()?;
        let t = &v["embeddings"];
        let n = |v: &Value| usize::try_from(v.as_u64()?).ok();
        let (rows, dim) = (n(&t["shape"][0])?, n(&t["shape"][1])?);
        let at = body.checked_add(n(&t["data_offsets"][0])?)?;
        let end = at.checked_add(rows.checked_mul(dim)?.checked_mul(4)?)?;
        let mut words: Value = serde_json::from_slice(tokenizer).ok()?;
        let vocab = words["model"]["vocab"].take();
        let unknown = vocab["[UNK]"].as_u64()?;
        let data = bytemuck::pod_collect_to_vec(data.get(at..end).filter(|_| t["dtype"] == "F32" && dim > 0)?);
        Some(Model { data, rows, dim, vocab, unknown })
    }

    fn pieces(&self, word: &str) -> Vec<usize> {
        let (mut out, mut from) = (Vec::new(), 0);
        if word.chars().count() > WORD {
            return out;
        }
        while from < word.len() {
            let ends = word[from..].char_indices().map(|(i, c)| from + i + c.len_utf8()).rev();
            let found = ends.into_iter().find_map(|to| {
                let id = if from == 0 { self.vocab.get(&word[..to]) } else { self.vocab.get(format!("##{}", &word[from..to])) };
                Some((id?.as_u64()?, to))
            });
            let Some((id, to)) = found.filter(|f| f.0 != self.unknown && (f.0 as usize) < self.rows) else { return Vec::new() };
            out.push(id as usize);
            from = to;
        }
        out
    }

    fn embed(&self, text: &str, seen: &mut HashMap<String, Vec<usize>>) -> Vec<f32> {
        let (mut sum, mut n) = (vec![0.0f32; self.dim], 0);
        words(text, |word| {
            if !seen.contains_key(word) {
                seen.insert(word.into(), self.pieces(word));
            }
            for &id in &seen[word] {
                sum.iter_mut().zip(&self.data[id * self.dim..][..self.dim]).for_each(|(s, v)| *s += v);
                n += 1;
            }
            n < TOKENS
        });
        let long = sum.iter().map(|v| v * v).sum::<f32>().sqrt();
        if long > 0.0 {
            sum.iter_mut().for_each(|v| *v /= long);
        }
        sum
    }
}

fn plain(c: char) -> char {
    const FOLDED: [(&str, char); 19] = [
        ("àáâãäåāăą", 'a'),
        ("çćĉċč", 'c'),
        ("ď", 'd'),
        ("èéêëēĕėęě", 'e'),
        ("ĝğġģ", 'g'),
        ("ĥ", 'h'),
        ("ìíîïĩīĭį", 'i'),
        ("ĵ", 'j'),
        ("ķ", 'k'),
        ("ĺļľ", 'l'),
        ("ñńņň", 'n'),
        ("òóôõöōŏő", 'o'),
        ("ŕŗř", 'r'),
        ("śŝşšș", 's'),
        ("ţťț", 't'),
        ("ùúûüũūŭůűų", 'u'),
        ("ŵ", 'w'),
        ("ýÿŷ", 'y'),
        ("źżž", 'z'),
    ];
    if c.is_ascii() { c } else { FOLDED.iter().find(|f| f.0.contains(c)).map_or(c, |f| f.1) }
}

fn mark(c: char) -> bool {
    c.is_ascii_punctuation() || matches!(c, '\u{A1}' | '\u{A7}' | '\u{AB}' | '\u{B6}' | '\u{B7}' | '\u{BB}' | '\u{BF}' | '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205E}' | '\u{3001}'..='\u{3003}' | '\u{3008}'..='\u{3011}')
}

fn alone(c: char) -> bool {
    mark(c) || matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{2CEAF}')
}

fn words(text: &str, mut each: impl FnMut(&str) -> bool) {
    let mut word = String::new();
    for c in text.chars().flat_map(char::to_lowercase).chain([' ']) {
        let gap = c.is_whitespace();
        if (gap || alone(c)) && !word.is_empty() {
            if !each(&word) {
                return;
            }
            word.clear();
        }
        if alone(c) {
            if !each(c.encode_utf8(&mut [0; 4])) {
                return;
            }
        } else if !gap && !c.is_control() && c != '\u{FFFD}' && !matches!(c, '\u{300}'..='\u{36F}') {
            word.push(plain(c));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> (Vec<u8>, Vec<u8>) {
        let rows: [[f32; 2]; 6] = [[9.0, 9.0], [1.0, 0.0], [0.8, 0.2], [0.0, 1.0], [0.0, 2.0], [0.1, 0.1]];
        let head = format!(r#"{{"embeddings":{{"dtype":"F32","shape":[6,2],"data_offsets":[0,{}]}}}}"#, 6 * 2 * 4);
        let mut data = (head.len() as u64).to_le_bytes().to_vec();
        data.extend(head.as_bytes());
        data.extend(rows.iter().flatten().flat_map(|v| v.to_le_bytes()));
        (data, br###"{"model":{"vocab":{"[UNK]":0,"cat":1,"kitten":2,"tax":3,"##es":4,"!":5}}}"###.to_vec())
    }

    #[test]
    fn a_tiny_model_ranks_by_meaning_and_leaves_unknown_words_out() {
        let dir = std::env::temp_dir().join(format!("nova-meaning-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (data, words) = tiny();
        std::fs::write(dir.join(FILES[1].0), &data).unwrap();
        std::fs::write(dir.join(FILES[0].0), &words).unwrap();
        let texts = ["Kitten", "taxes", "nothing here", "CÁT zebra"].map(String::from);
        let r = rank_in(&dir, "cat", &texts).unwrap();
        assert!((r[0] - 0.8 / 0.68f32.sqrt()).abs() < 1e-5, "{r:?}");
        assert_eq!((r[1], r[2], r[3]), (0.0, 0.0, 1.0), "whole words split into pieces, unknown ones count for nothing");
        let m = Model::parse(data.clone(), &words).unwrap();
        assert_eq!((m.pieces("taxes"), m.pieces("taxi"), m.pieces("cat")), (vec![3, 4], vec![], vec![1]), "a word with an unknown piece is unknown as a whole");
        assert!(Model::parse(data[..data.len() - 1].to_vec(), &words).is_none() && Model::parse(vec![255; 40], &words).is_none(), "a cut or broken file is refused");
        assert!(rank("cat", &texts).is_none(), "no model, no ranking");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "needs NOVA_MEANING, a folder with the real model"]
    fn the_real_model_on_5000_parts() {
        let dir = PathBuf::from(std::env::var("NOVA_MEANING").unwrap());
        for (name, size, sum) in FILES {
            let b = std::fs::read(dir.join(name)).unwrap();
            assert!(b.len() as u64 == size && crate::agents::undo::sha256(&b) == sum);
        }
        let near = ["The cat sat on the mat.", "Café naïve résumé, isn't it?", "How do I ship a new version of the app?", "Quarterly taxes are due in April"].map(String::from);
        println!("{:?}", rank_in(&dir, "releasing software", &near).unwrap());
        let words: Vec<&str> = "the release needs a signed installer because windows warns about unknown publishers and users stop there so we test the update path from each old version before the tag is pushed to main".split(' ').collect();
        let texts: Vec<String> = (0..5000).map(|i| (0..150).map(|j| words[(i * 7 + j * (i % 11 + 1)) % words.len()]).collect::<Vec<_>>().join(" ") + &format!(" item{i}")).collect();
        for _ in 0..3 {
            let from = std::time::Instant::now();
            assert_eq!(rank_in(&dir, "how do I publish a version", &texts).unwrap().len(), 5000);
            println!("5000 parts, {} KB: {:?}", texts.iter().map(String::len).sum::<usize>() / 1024, from.elapsed());
        }
    }
}
