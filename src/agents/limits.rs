use super::Window;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub type Limits = Vec<(String, Window)>;

fn span(mins: u64) -> String {
    match mins {
        m if m % 1440 == 0 => format!("{}d", m / 1440),
        m if m % 60 == 0 => format!("{}h", m / 60),
        m => format!("{m}m"),
    }
}

fn share(used: f64) -> Option<f64> {
    used.is_finite().then(|| used.clamp(0.0, 1.0))
}

pub fn read(provider: &str, r: &Value) -> Option<Limits> {
    let mut found: Vec<(u64, String, Window)> = match provider {
        "codex" => [&r["rateLimits"]["primary"], &r["rateLimits"]["secondary"]]
            .into_iter()
            .filter_map(|w| {
                let mins = w["windowDurationMins"].as_u64().unwrap_or(0);
                Some((mins, if mins == 0 { "Limit".into() } else { span(mins) }, Window { used: share(w["usedPercent"].as_f64()? / 100.0)?, resets_at: w["resetsAt"].as_u64().unwrap_or(0) }))
            })
            .collect(),
        "kiro" => {
            let resets_at = r["data"]["billingCycleReset"].as_str().and_then(|d| super::parse::instant(&format!("{d}T00:00:00Z"))).unwrap_or(0);
            let rows = r["data"]["usageBreakdowns"].as_array().into_iter().flatten().filter(|b| b["hasLimit"] != false);
            rows.filter_map(|b| {
                let limit = b["limit"].as_f64().filter(|l| *l > 0.0)?;
                let name: String = b["displayName"].as_str().unwrap_or("Credits").chars().filter(|c| !c.is_control()).take(20).collect();
                Some((0, name, Window { used: share(b["used"].as_f64()? / limit)?, resets_at }))
            })
            .collect()
        }
        _ => Vec::new(),
    };
    found.sort_by_key(|w| std::cmp::Reverse(w.0));
    let windows: Limits = found.into_iter().take(2).map(|w| (w.1, w.2)).collect();
    (!windows.is_empty()).then_some(windows)
}

pub fn save(l: &Limits) -> Value {
    l.iter().map(|(label, w)| json!({"label": label, "used": w.used, "resets_at": w.resets_at})).collect()
}

pub fn load(v: &Value) -> Option<Limits> {
    let window = |w: &Value| Some((w["label"].as_str()?.chars().take(20).collect(), Window { used: share(w["used"].as_f64()?)?, resets_at: w["resets_at"].as_u64().unwrap_or(0) }));
    let l: Limits = v.as_array()?.iter().take(2).filter_map(window).collect();
    (!l.is_empty()).then_some(l)
}

pub fn save_all(all: &BTreeMap<String, Limits>) -> Value {
    Value::Object(all.iter().map(|(k, l)| (k.clone(), save(l))).collect())
}

pub fn load_all(v: &Value) -> BTreeMap<String, Limits> {
    v.as_object().into_iter().flatten().filter(|(k, _)| super::acp::PROVIDERS.iter().any(|p| p.id == crate::accounts::split(k).0)).filter_map(|(k, l)| Some((k.clone(), load(l)?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_rate_limits_become_windows_with_the_longest_first() {
        let free = json!({"ordinaryUsageAllowed": true, "rateLimits": {"limitId": "codex", "primary": {"usedPercent": 0, "windowDurationMins": 43200, "resetsAt": 1799290836u64}, "secondary": null, "planType": "free"}});
        assert_eq!(read("codex", &free), Some(vec![("30d".into(), Window { used: 0.0, resets_at: 1799290836 })]));
        let paid = json!({"rateLimits": {"primary": {"usedPercent": 42.5, "windowDurationMins": 300, "resetsAt": 100}, "secondary": {"usedPercent": 12, "windowDurationMins": 10080, "resetsAt": 900}}});
        let l = read("codex", &paid).unwrap();
        assert_eq!(l.iter().map(|w| (w.0.as_str(), w.1.used)).collect::<Vec<_>>(), [("7d", 0.12), ("5h", 0.425)]);
        assert_eq!(read("codex", &json!({"rateLimits": {"primary": null, "secondary": null}})), None);
    }

    #[test]
    fn kiro_usage_reads_credits_against_the_plan_limit_and_the_reset_day() {
        let said = json!({"success": true, "message": "Estimated Usage | resets on 2027-01-01 | KIRO STUDENT", "data": {"planName": "KIRO STUDENT", "billingCycleReset": "2027-01-01", "usageBreakdowns": [{"resourceType": "CREDIT", "displayName": "Credits", "used": 250.0, "limit": 1000.0, "percentage": 25.0, "hasLimit": true}], "bonusCredits": []}});
        assert_eq!(read("kiro", &said), Some(vec![("Credits".into(), Window { used: 0.25, resets_at: 1798761600 })]));
        assert_eq!(read("kiro", &json!({"data": {"usageBreakdowns": [{"used": 3.0, "limit": 0.0}]}})), None, "no limit, no ring");
        assert_eq!(read("opencode", &said), None);
    }

    #[test]
    fn the_cache_round_trips_and_drops_unknown_providers() {
        let all = BTreeMap::from([("codex".to_string(), vec![("5h".to_string(), Window { used: 0.5, resets_at: 7 })]), ("codex/Work".to_string(), vec![("5h".to_string(), Window { used: 1.0, resets_at: 9 })]), ("nope".to_string(), vec![("x".to_string(), Window { used: 0.1, resets_at: 0 })])]);
        let back = load_all(&save_all(&all));
        assert_eq!(back.keys().collect::<Vec<_>>(), ["codex", "codex/Work"], "each login keeps its own numbers");
        assert_eq!(back["codex"], all["codex"]);
    }
}
