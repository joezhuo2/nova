use crate::agents::import::rollouts;
use crate::usage::{self, Tokens};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const SETTLE: Duration = Duration::from_millis(400);
const CLAUDE: [(&str, [f64; 3]); 17] = [
    ("claude-fable-5-2", [8.0, 0.2, 40.0]),
    ("claude-mythos-5-2", [8.0, 0.2, 40.0]),
    ("claude-fable-5-1", [10.0, 0.25, 50.0]),
    ("claude-mythos-5-1", [10.0, 0.25, 50.0]),
    ("claude-fable-5", [10.0, 1.0, 50.0]),
    ("claude-opus-5-6", [4.0, 0.2, 20.0]),
    ("claude-opus-5-5", [4.0, 0.2, 20.0]),
    ("claude-opus-5", [5.0, 0.5, 25.0]),
    ("claude-opus-4-8", [5.0, 0.5, 25.0]),
    ("claude-opus-4-7", [5.0, 0.5, 25.0]),
    ("claude-opus-4-6", [5.0, 0.5, 25.0]),
    ("claude-opus-4-5", [5.0, 0.5, 25.0]),
    ("claude-sonnet-5-6", [2.0, 0.1, 10.0]),
    ("claude-sonnet-5-5", [2.0, 0.1, 10.0]),
    ("claude-sonnet-5", [2.0, 0.2, 10.0]),
    ("claude-sonnet-4-6", [3.0, 0.3, 15.0]),
    ("claude-haiku-4-5", [1.0, 0.1, 5.0]),
];
const HAIKU: (&str, u64) = ("claude-haiku-5-5", 100_000);
const FAST_CLAUDE: [&str; 5] = ["claude-fable-5-2", "claude-mythos-5-2", "claude-opus-5-6", "claude-opus-5-5", "claude-opus-5"];
const OPENAI: [(&str, [f64; 3]); 18] = [
    ("gpt-6.3-astra", [8.0, 0.4, 40.0]),
    ("gpt-6.2-astra", [8.0, 0.4, 40.0]),
    ("gpt-6-astra", [10.0, 1.0, 50.0]),
    ("gpt-6.2-sol", [2.0, 0.1, 10.0]),
    ("gpt-6.1-sol", [2.0, 0.1, 10.0]),
    ("gpt-6-sol", [2.0, 0.2, 10.0]),
    ("gpt-6.1-terra", [1.0, 0.05, 5.0]),
    ("gpt-6-luna", [0.1, 0.01, 0.5]),
    ("gpt-5.6-sol", [5.0, 0.5, 30.0]),
    ("gpt-5.6-terra", [2.0, 0.2, 12.0]),
    ("gpt-5.6-luna", [0.2, 0.02, 1.2]),
    ("gpt-5.5", [5.0, 0.5, 30.0]),
    ("gpt-5.4", [2.5, 0.25, 15.0]),
    ("gpt-5.4-mini", [0.75, 0.075, 4.5]),
    ("gpt-5.4-nano", [0.2, 0.02, 1.25]),
    ("gpt-5.3-codex", [1.75, 0.175, 14.0]),
    ("gpt-5.2", [1.75, 0.175, 14.0]),
    ("gpt-5.1", [1.25, 0.125, 10.0]),
];
const LONG_PROMPT: u64 = 272_000;
const ULTRAFAST_PROMO_ENDS: u64 = 1_803_888_000;

#[derive(Clone, Default, Debug, PartialEq)]
struct Call {
    model: String,
    tokens: Tokens,
    hour: u64,
    tier: String,
    at: u64,
    us: bool,
}

fn openai_times(id: &str, c: &Call, steep: bool) -> Option<f64> {
    match (c.tier.as_str(), id) {
        ("" | "default" | "standard", _) => Some(1.0),
        ("priority" | "fast", "gpt-5.4-nano") => None,
        ("priority" | "fast", "gpt-5.5" | "gpt-5.4") if steep => None,
        ("priority" | "fast", "gpt-5.5") => Some(2.5),
        ("priority" | "fast", _) => Some(2.0),
        ("ultrafast", "gpt-6.2-astra" | "gpt-6.2-sol") if c.at < ULTRAFAST_PROMO_ENDS => Some(3.0),
        ("ultrafast", "gpt-6.2-astra" | "gpt-6.2-sol" | "gpt-6.1-sol" | "gpt-6-astra") => Some(6.0),
        ("flex", "gpt-6.3-astra" | "gpt-6.2-astra" | "gpt-6.2-sol" | "gpt-5.4-nano" | "gpt-5.3-codex") => None,
        ("flex", _) => Some(0.5),
        _ => None,
    }
}

fn dollars(c: &Call) -> Option<f64> {
    let t = &c.tokens;
    let prompt = t.input + t.read + t.write + c.hour;
    if prompt + t.output == 0 {
        return Some(0.0);
    }
    let listed = |all: &[(&str, [f64; 3])], id: &str| all.iter().find(|m| m.0 == id).map(|m| m.1);
    let (rate, times) = if let Some(id) = c.model.strip_prefix("codex:") {
        let [input, read, output] = listed(&OPENAI, id)?;
        let steep = prompt > LONG_PROMPT && !["gpt-5.4-mini", "gpt-5.4-nano", "gpt-5.3-codex", "gpt-5.2", "gpt-5.1"].contains(&id);
        (if steep { [input * 2.0, read * 2.0, output * 1.5] } else { [input, read, output] }, openai_times(id, c, steep)?)
    } else {
        let id = c.model.trim_end_matches("[1m]");
        let id = id.rsplit_once('-').filter(|(_, day)| day.len() == 8 && day.bytes().all(|b| b.is_ascii_digit())).map_or(id, |s| s.0);
        let rate = if id == HAIKU.0 { if prompt > HAIKU.1 { [0.5, 0.05, 2.5] } else { [0.1, 0.01, 0.5] } } else { listed(&CLAUDE, id)? };
        let times = match c.tier.as_str() {
            "" | "standard" => 1.0,
            "fast" if FAST_CLAUDE.contains(&id) => 2.0,
            _ => return None,
        };
        (rate, times)
    };
    let times = times * if c.us { 1.1 } else { 1.0 };
    let sum = (t.input as f64 + t.write as f64 * 1.25 + c.hour as f64 * 2.0) * rate[0] + t.read as f64 * rate[1] + t.output as f64 * rate[2];
    Some(sum * times / 1e6)
}

fn claude_call(line: &str) -> Option<(String, Call)> {
    if !line.contains("\"assistant\"") || !line.contains("\"usage\"") {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    let (m, u) = (&v["message"], &v["message"]["usage"]);
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    let model = m["model"].as_str().filter(|m| v["type"] == "assistant" && !m.starts_with('<'))?;
    let written = n("cache_creation_input_tokens");
    let hour = u["cache_creation"]["ephemeral_1h_input_tokens"].as_u64().unwrap_or(0).min(written);
    let tokens = Tokens { input: n("input_tokens"), output: n("output_tokens"), write: written - hour, read: n("cache_read_input_tokens") };
    Some((m["id"].as_str()?.into(), Call { model: model.into(), tokens, hour, tier: u["speed"].as_str().unwrap_or_default().into(), at: 0, us: u["inference_geo"] == "us" }))
}

#[derive(Default)]
struct Ledger {
    read: HashMap<PathBuf, u64>,
    calls: HashMap<String, Call>,
    counted: f64,
    totals: HashMap<PathBuf, HashSet<String>>,
}

fn codex_total(line: &[u8]) -> Option<String> {
    let v: Value = std::str::from_utf8(line).ok().filter(|l| l.contains("\"token_count\"")).and_then(|l| serde_json::from_str(l).ok())?;
    let total = &v["payload"]["info"]["total_token_usage"];
    total.is_object().then(|| total.to_string())
}

impl Ledger {
    fn total(&self) -> Option<f64> {
        self.calls.values().map(dollars).sum::<Option<f64>>().filter(|d| *d > 0.0).map(|d| d.max(self.counted))
    }

    fn main(&self, id: &str) -> Option<PathBuf> {
        self.read.keys().find(|f| f.file_stem().is_some_and(|s| s == id) && f.exists()).cloned()
    }

    fn claude(&mut self, main: &Path) {
        let mut files = vec![main.to_path_buf()];
        rollouts(&main.with_extension("").join("subagents"), &mut files);
        let size = |f: &Path| f.metadata().map_or(0, |m| m.len());
        if self.read.iter().any(|(f, at)| size(f) < *at) {
            *self = Ledger::default();
        }
        for file in files {
            let at = self.read.entry(file.clone()).or_default();
            if size(&file) <= *at {
                continue;
            }
            let Ok(mut from) = File::open(&file).map(BufReader::new) else { continue };
            if from.seek(SeekFrom::Start(*at)).is_err() {
                continue;
            }
            let mut line = Vec::new();
            while from.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) && line.ends_with(b"\n") {
                *at += line.len() as u64;
                if file == main && line.windows(12).any(|w| w == b"\"cost-state\"") {
                    let v: Value = serde_json::from_slice(&line).unwrap_or_default();
                    self.counted = self.counted.max(v["totalCostUSD"].as_f64().filter(|_| v["type"] == "cost-state").unwrap_or(0.0));
                }
                if let Some((id, c)) = std::str::from_utf8(&line).ok().and_then(claude_call) {
                    let old = self.calls.entry(id).or_insert_with(|| c.clone());
                    let (a, b) = (old.tokens, c.tokens);
                    old.tokens = Tokens { input: a.input.max(b.input), output: a.output.max(b.output), write: a.write.max(b.write), read: a.read.max(b.read) };
                    old.hour = old.hour.max(c.hour);
                }
                line.clear();
            }
        }
    }

    fn codex(&mut self, main: &Path, sid: &str) {
        let mut files = vec![(main.to_path_buf(), false)];
        if let Some(root) = main.ancestors().find(|d| d.ends_with("sessions")) {
            let (mut all, mut family) = (Vec::new(), HashSet::from([sid.to_string()]));
            rollouts(root, &mut all);
            all.retain(|f| f.file_name() > main.file_name());
            all.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
            for f in all {
                let mut first = String::new();
                _ = File::open(&f).and_then(|f| BufReader::new(f).read_line(&mut first));
                let meta = &serde_json::from_str::<Value>(&first).unwrap_or_default()["payload"];
                let parent = meta["source"]["subagent"]["thread_spawn"]["parent_thread_id"].as_str();
                if let Some(id) = meta["id"].as_str().filter(|_| parent.is_some_and(|p| family.contains(p))) {
                    family.insert(id.into());
                    files.push((f, meta["history_mode"] != "paginated"));
                }
            }
        }
        for (k, (file, copies)) in files.iter().enumerate() {
            let Ok(bytes) = std::fs::read(&file) else { continue };
            if self.read.insert(file.clone(), bytes.len() as u64) == Some(bytes.len() as u64) {
                continue;
            }
            let (mut own, mut at, mut copied, mut copying) = (HashSet::new(), 0, 0, *copies);
            for line in bytes.split_inclusive(|b| *b == b'\n') {
                at += line.len();
                let Some(total) = codex_total(line) else { continue };
                copying &= files[..k].iter().filter_map(|f| self.totals.get(&f.0)).any(|t| t.contains(&total));
                if copying {
                    copied = at;
                }
                own.insert(total);
            }
            self.totals.insert(file.clone(), own);
            let skipped = usage::parse_codex(&bytes[..copied], "").replies.len();
            let tier = |l: &[u8]| {
                let v: Value = std::str::from_utf8(l).ok().filter(|l| l.contains("\"service_tier\"")).and_then(|l| serde_json::from_str(l).ok())?;
                let tier = v["payload"]["thread_settings"].get("service_tier")?.as_str().unwrap_or_default();
                Some((v["timestamp"].as_str().and_then(crate::agents::parse::instant)?, tier.to_string()))
            };
            let tiers: Vec<(u64, String)> = bytes.split(|b| *b == b'\n').filter_map(tier).collect();
            for (k, r) in usage::parse_codex(&bytes[..], "").replies.into_iter().enumerate().skip(skipped) {
                let tier = tiers.iter().rev().find(|t| t.0 <= r.at).map(|t| t.1.clone()).unwrap_or_default();
                self.calls.insert(format!("{}#{k}", file.display()), Call { model: r.model, tokens: r.tokens, tier, at: r.at, ..Call::default() });
            }
        }
    }
}

#[derive(Default)]
struct Chat {
    seen: Option<(u64, bool)>,
    busy: bool,
    ledger: Ledger,
    dollars: Option<f64>,
}

type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
pub struct Costs {
    chats: HashMap<String, Arc<Mutex<Chat>>>,
    pub wake: Option<Wake>,
}

impl Costs {
    pub fn of(&mut self, id: &str, codex: bool, seen: (u64, bool), roots: &[PathBuf]) -> Option<f64> {
        let chat = self.chats.entry(id.into()).or_default();
        let mut c = chat.lock().unwrap();
        if c.seen != Some(seen) && !c.busy && !cfg!(test) {
            (c.seen, c.busy) = (Some(seen), true);
            let (chat, id, roots, wake) = (chat.clone(), id.to_string(), roots.to_vec(), self.wake.clone());
            std::thread::spawn(move || {
                std::thread::sleep(SETTLE);
                let mut ledger = std::mem::take(&mut chat.lock().unwrap().ledger);
                if codex {
                    if let Some((sid, path)) = crate::agents::chats::rollout(&id) {
                        ledger.codex(&path, &sid);
                    }
                } else if let Some(path) = ledger.main(&id).or_else(|| roots.iter().find_map(|r| crate::agents::export::find_in(r, &id))) {
                    ledger.claude(&path);
                }
                let dollars = ledger.total();
                {
                    let mut c = chat.lock().unwrap();
                    (c.ledger, c.dollars, c.busy) = (ledger, dollars, false);
                }
                if let Some(wake) = wake {
                    wake();
                }
            });
        }
        c.dollars
    }
}

pub fn priced(model: &str, tokens: &Tokens) -> f64 {
    dollars(&Call { model: model.into(), tokens: *tokens, ..Call::default() }).unwrap_or(0.0)
}

pub fn words(dollars: f64) -> String {
    if dollars < 0.01 { "<$0.01".into() } else { format!("~${dollars:.2}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(model: &str, [input, write, hour, read, output]: [u64; 5]) -> Call {
        Call { model: model.into(), tokens: Tokens { input, output, write, read }, hour, ..Call::default() }
    }

    #[test]
    fn each_kind_of_token_has_its_price_and_an_unknown_model_has_none() {
        let cost = |c: Call| dollars(&c).map(|d| (d * 1e6).round() / 1e6);
        let m = 1_000_000;
        assert_eq!(cost(call("claude-opus-5-6", [m, m, m, m, m])), Some(4.0 + 5.0 + 8.0 + 0.2 + 20.0));
        assert_eq!(cost(call("claude-haiku-4-5-20251001", [m, 0, 0, 0, m])), Some(6.0), "a dated id is the same model");
        assert_eq!((cost(call("claude-haiku-5-5", [100_000, 0, 0, 0, 0])), cost(call("claude-haiku-5-5", [0, 0, 0, 200_000, 0]))), (Some(0.01), Some(0.01)), "Haiku 5.5 costs five times as much past 100K");
        assert_eq!((cost(call("codex:gpt-6.3-astra", [200_000, 0, 0, 0, 10_000])), cost(call("codex:gpt-6.3-astra", [300_000, 0, 0, 0, 10_000]))), (Some(2.0), Some(5.4)), "long prompts cost more");
        assert_eq!(cost(Call { tier: "fast".into(), us: true, ..call("claude-opus-5-5", [m, 0, 0, 0, 0]) }), Some(8.8));
        for unknown in ["claude-opus-9", "gpt-6-luna", "codex:", "codex:gpt-9", "us.anthropic.claude-opus-5-6", "qwen3"] {
            assert_eq!(cost(call(unknown, [1, 0, 0, 0, 1])), None, "{unknown}");
        }
        assert_eq!(cost(Call { tier: "fast".into(), ..call("claude-sonnet-5-6", [1, 0, 0, 0, 1]) }), None, "no fast price is listed for it");
        let tier = |tier: &str, at, id: &str, input| cost(Call { tier: tier.into(), at, ..call(&format!("codex:{id}"), [input, 0, 0, 0, 0]) });
        let (now, march) = (crate::agents::parse::instant("2027-02-28T23:59:59-08:00").unwrap(), crate::agents::parse::instant("2027-03-01T00:00:00-08:00").unwrap());
        assert_eq!([now, march].map(|at| tier("ultrafast", at, "gpt-6.2-astra", 100_000)), [Some(2.4), Some(4.8)], "the promotion ends on March 1 2027, Pacific time");
        assert_eq!((tier("ultrafast", now, "gpt-6.1-sol", 100_000), tier("ultrafast", now, "gpt-6.3-astra", 100_000)), (Some(1.2), None));
        assert_eq!((tier("flex", now, "gpt-6-sol", 100_000), tier("flex", now, "gpt-6.2-sol", 100_000)), (Some(0.1), None));
        assert_eq!((tier("priority", now, "gpt-5.5", 100_000), tier("fast", now, "gpt-5.5", 300_000), tier("default", now, "gpt-5.5", 100_000)), (Some(1.25), None, Some(0.5)));
        assert_eq!((tier("warp", now, "gpt-6-sol", 1), cost(Call { tier: "warp".into(), ..call("claude-opus-5-6", [1, 0, 0, 0, 0]) })), (None, None), "an unknown tier has no price");
        assert_eq!((words(0.004), words(0.42), words(12.345)), ("<$0.01".into(), "~$0.42".into(), "~$12.35".into()));
    }

    #[test]
    fn a_chat_is_counted_once_with_its_subagents_and_grows_with_its_transcript() {
        let root = std::env::temp_dir().join(format!("nova-cost-{}", std::process::id()));
        let (main, side) = (root.join("s.jsonl"), root.join("s").join("subagents").join("workflows").join("agent-1.jsonl"));
        std::fs::create_dir_all(side.parent().unwrap()).unwrap();
        let said = |id: &str, model: &str, out: u64| format!("{}\n", serde_json::json!({"type": "assistant", "message": {"id": id, "model": model, "usage": {"input_tokens": 0, "cache_creation_input_tokens": 1_000_000, "cache_creation": {"ephemeral_1h_input_tokens": 1_000_000}, "output_tokens": out}}}));
        std::fs::write(&main, said("a", "claude-opus-5-6", 1) + &said("a", "claude-opus-5-6", 1_000_000) + &said("x", "<synthetic>", 5)).unwrap();
        let mut l = Ledger::default();
        l.claude(&main);
        assert_eq!((l.total(), l.main("s")), (Some(28.0), Some(main.clone())), "the last line of a reply has all its output");
        std::fs::write(&side, said("a", "claude-opus-5-6", 1) + &said("b", "claude-sonnet-5-6", 0)).unwrap();
        l.claude(&main);
        assert_eq!(l.total(), Some(32.0), "a reply copied into a subagent's file counts once");
        let whole = std::fs::read_to_string(&main).unwrap();
        let next = said("c", "claude-sonnet-5-6", 0);
        std::fs::write(&main, format!("{whole}{}", &next[..40])).unwrap();
        l.claude(&main);
        assert_eq!(l.total(), Some(32.0), "a half written line waits");
        std::fs::write(&main, format!("{whole}{next}")).unwrap();
        l.claude(&main);
        assert_eq!(l.total(), Some(36.0));
        std::fs::write(&main, format!("{whole}{next}{}\n", serde_json::json!({"type": "cost-state", "totalCostUSD": 36.5}))).unwrap();
        l.claude(&main);
        assert_eq!(l.total(), Some(36.5), "the CLI also counts calls it leaves out of the transcript");
        std::fs::write(&main, said("z", "some-model", 1)).unwrap();
        l.claude(&main);
        assert_eq!(l.total(), None, "one model without a price leaves the chat without a number");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_codex_chat_adds_the_threads_it_spawned_and_fast_turns() {
        let root = std::env::temp_dir().join(format!("nova-cost-codex-{}", std::process::id()));
        let day = root.join("sessions").join("2026");
        std::fs::create_dir_all(&day).unwrap();
        let rollout = |name: &str, id: &str, source: Value, tier: &str| {
            let lines = [
                serde_json::json!({"timestamp": "2026-12-08T03:00:00Z", "type": "session_meta", "payload": {"id": id, "source": source, "history_mode": "paginated"}}),
                serde_json::json!({"timestamp": "2026-12-08T03:00:00Z", "type": "event_msg", "payload": {"type": "thread_settings_applied", "thread_settings": {"service_tier": tier}}}),
                serde_json::json!({"timestamp": "2026-12-08T03:00:01Z", "type": "turn_context", "payload": {"model": "gpt-6.3-astra"}}),
                serde_json::json!({"timestamp": "2026-12-08T03:00:05Z", "type": "event_msg", "payload": {"type": "token_count", "info": {"total_token_usage": {"input_tokens": 200_000, "cached_input_tokens": 100_000, "cache_write_input_tokens": 100_000, "output_tokens": 0}}}}),
            ];
            let path = day.join(format!("rollout-{name}-{id}.jsonl"));
            std::fs::write(&path, lines.map(|l| format!("{l}\n")).concat()).unwrap();
            path
        };
        let main = rollout("1", "m", "cli".into(), "default");
        rollout("2", "k", serde_json::json!({"subagent": {"thread_spawn": {"parent_thread_id": "m"}}}), "priority");
        rollout("3", "o", "cli".into(), "default");
        let mut l = Ledger::default();
        l.codex(&main, "m");
        l.codex(&main, "m");
        assert_eq!(l.total().map(|d| (d * 1e6).round() / 1e6), Some(1.04 + 2.08), "written tokens are not counted as input too");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_codex_subagent_that_starts_with_its_parents_lines_counts_only_its_own() {
        let root = std::env::temp_dir().join(format!("nova-cost-fork-{}", std::process::id()));
        let day = root.join("sessions").join("2026");
        std::fs::create_dir_all(&day).unwrap();
        let meta = |id: &str, parent: &str| serde_json::json!({"type": "session_meta", "payload": {"id": id, "history_mode": "legacy", "source": {"subagent": {"thread_spawn": {"parent_thread_id": parent}}}}});
        let model = serde_json::json!({"type": "turn_context", "payload": {"model": "gpt-6-sol"}});
        let used = |n: u64| serde_json::json!({"type": "event_msg", "payload": {"type": "token_count", "info": {"total_token_usage": {"input_tokens": n * 100_000, "output_tokens": 0}}}});
        let write = |name: &str, lines: &[Value]| {
            let path = day.join(name);
            std::fs::write(&path, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
            path
        };
        let main = write("rollout-1-m.jsonl", &[meta("m", ""), model.clone(), used(1), used(2), used(3)]);
        write("rollout-2-k.jsonl", &[meta("k", "m"), meta("m", ""), model.clone(), used(1), used(2), used(4)]);
        write("rollout-3-g.jsonl", &[meta("g", "k"), model.clone(), used(4), used(5)]);
        write("rollout-4-f.jsonl", &[meta("f", "m"), model.clone(), used(1), used(2)]);
        let mut l = Ledger::default();
        for turn in [0.0, 0.2] {
            l.codex(&main, "m");
            assert_eq!(l.total().map(|d| (d * 1e6).round() / 1e6), Some(0.6 + 0.4 + 0.2 + turn));
            write("rollout-2-k.jsonl", &[meta("k", "m"), meta("m", ""), model.clone(), used(1), used(2), used(4), used(5)]);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    #[ignore]
    fn real_transcripts_match_the_cli() {
        let root = std::env::home_dir().unwrap().join(".claude");
        for p in std::fs::read_dir(root.join("projects")).unwrap().flatten() {
            for f in std::fs::read_dir(p.path()).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "jsonl")) {
                let text = std::fs::read_to_string(&f).unwrap_or_default();
                if let Some(v) = text.lines().rev().find(|l| l.contains("\"cost-state\"")).and_then(|l| serde_json::from_str::<Value>(l).ok()) {
                    let mut l = Ledger::default();
                    l.claude(&f);
                    println!("{:?} cli {:.3} nova {:?}", f.file_stem().unwrap(), v["totalCostUSD"].as_f64().unwrap_or(0.0), l.total());
                }
            }
        }
    }
}
