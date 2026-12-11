use super::diff::Hunk;
use serde_json::Value;

fn joined(v: &Value) -> String {
    match v {
        Value::Array(parts) => parts.iter().filter_map(Value::as_str).collect(),
        _ => v.as_str().unwrap_or_default().to_string(),
    }
}

fn unstyled(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            chars.by_ref().find(|c| c.is_ascii_alphabetic());
        } else {
            out.push(c);
        }
    }
    out
}

fn fenced(text: &str, lang: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}{lang}\n{}\n{fence}\n\n", text.trim_end_matches('\n'))
}

fn output(o: &Value) -> Option<String> {
    let data = &o["data"];
    // shortcut: an image output shows as one line, show the picture once messages can draw images
    if data["image/png"].is_string() || data["image/jpeg"].is_string() || o["image"].is_object() {
        return Some("*image output*\n\n".into());
    }
    let text = match o["output_type"].as_str() {
        Some("error") if o["traceback"].is_array() => o["traceback"].as_array()?.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"),
        Some("error") => format!("{}: {}", o["ename"].as_str()?, o["evalue"].as_str().unwrap_or_default()),
        _ if !o["text"].is_null() => joined(&o["text"]),
        _ => joined(&data["text/plain"]),
    };
    let text = unstyled(&text);
    (!text.trim().is_empty()).then(|| fenced(&text, "output"))
}

fn cell(c: &Value, lang: &str) -> String {
    let source = joined(&c["source"]);
    match c["cell_type"].as_str().or(c["cellType"].as_str()) {
        Some("markdown") => format!("**Markdown**\n\n{}\n\n", source.trim_end()),
        Some("raw") => format!("**Raw**\n\n{}", fenced(&source, "")),
        _ => {
            let count = c["execution_count"].as_u64().map_or(" ".to_string(), |n| n.to_string());
            let lang = c["language"].as_str().unwrap_or(lang);
            let outputs: String = c["outputs"].as_array().into_iter().flatten().filter_map(output).collect();
            format!("**In [{count}]**\n\n{}{outputs}", fenced(&source, lang))
        }
    }
}

pub fn cells(cells: &[Value], lang: &str) -> String {
    let mut out = String::new();
    for c in cells {
        if out.len() > super::MESSAGE_CHARS {
            out.push_str("*More cells follow*");
            break;
        }
        out.push_str(&cell(c, lang));
    }
    out.trim_end().to_string()
}

pub fn file(text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(text).ok()?;
    let list = v["cells"].as_array().filter(|_| v["nbformat"] == 4)?;
    let meta = &v["metadata"];
    let lang = meta["language_info"]["name"].as_str().or(meta["kernelspec"]["language"].as_str()).unwrap_or("python");
    Some(cells(list, lang))
}

fn sources(text: &str) -> Option<Vec<(String, String)>> {
    if text.trim().is_empty() {
        return Some(Vec::new());
    }
    let v: Value = serde_json::from_str(text).ok()?;
    let list = v["cells"].as_array().filter(|_| v["nbformat"] == 4)?;
    Some(list.iter().map(|c| (c["cell_type"].as_str().unwrap_or("code").to_string(), joined(&c["source"]))).collect())
}

pub fn diff(old: &str, new: &str) -> Option<Vec<Hunk>> {
    let (a, b) = (sources(old)?, sources(new)?);
    let key = |c: &(String, String)| format!("{} {}", c.0, c.1);
    let (ka, kb): (Vec<String>, Vec<String>) = (a.iter().map(key).collect(), b.iter().map(key).collect());
    let mut lines = Vec::new();
    for pair in super::diff::pairs(&ka, &kb) {
        let (head, body): (String, Vec<String>) = match pair {
            (Some(i), Some(j)) if a[i] == b[j] => continue,
            (Some(i), Some(j)) => {
                let kind = if a[i].0 == b[j].0 { b[j].0.clone() } else { format!("{} → {}", a[i].0, b[j].0) };
                (format!("cell {} · {kind} · changed", j + 1), super::diff::hunks(&a[i].1, &b[j].1).into_iter().flat_map(|h| h.lines).collect())
            }
            (None, Some(j)) => (format!("cell {} · {} · added", j + 1, b[j].0), b[j].1.lines().map(|l| format!("+{l}")).collect()),
            (Some(i), None) => (format!("cell {} · {} · removed", i + 1, a[i].0), a[i].1.lines().map(|l| format!("-{l}")).collect()),
            (None, None) => continue,
        };
        lines.push(format!(" ── {head}"));
        lines.extend(body);
    }
    if lines.is_empty() {
        lines.push(" no cell source changed".into());
    }
    Some(vec![Hunk { old_start: 1, new_start: 1, lines }])
}

pub fn edit(input: &Value) -> String {
    let (mode, kind) = (input["edit_mode"].as_str().unwrap_or("replace"), input["cell_type"].as_str().unwrap_or("code"));
    let at = input["cell_id"].as_str().map(|c| format!("cell {c}"));
    let mut first = mode.chars();
    let head = [first.next().map(|f| f.to_uppercase().chain(first).collect()), at,(mode != "delete").then(|| kind.to_string())].into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let source = joined(&input["new_source"]);
    match (mode, kind) {
        ("delete", _) => format!("**{head}**"),
        (_, "markdown") => format!("**{head}**\n\n{}", source.trim_end()),
        _ => format!("**{head}**\n\n{}", fenced(&source, "python").trim_end()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_notebook_becomes_labelled_cells_with_text_outputs() {
        let nb = json!({"nbformat": 4, "metadata": {"language_info": {"name": "python"}}, "cells": [
            {"cell_type": "markdown", "source": ["# Load\n", "Reads the CSV."]},
            {"cell_type": "code", "execution_count": 3, "source": "df = load()\ndf.head()", "outputs": [
                {"output_type": "stream", "name": "stdout", "text": ["rows: 120\n"]},
                {"output_type": "execute_result", "data": {"text/plain": ["   a  b\n0  1  2"]}},
                {"output_type": "display_data", "data": {"image/png": "iVBORw0KGgo=", "text/plain": "<Figure>"}},
                {"output_type": "error", "ename": "KeyError", "evalue": "'c'", "traceback": ["\u{1b}[0;31mKeyError\u{1b}[0m: 'c'"]}
            ]}
        ]});
        let md = file(&nb.to_string()).expect("nbformat 4 reads");
        assert_eq!(md, "**Markdown**\n\n# Load\nReads the CSV.\n\n**In [3]**\n\n```python\ndf = load()\ndf.head()\n```\n\n```output\nrows: 120\n```\n\n```output\n   a  b\n0  1  2\n```\n\n*image output*\n\n```output\nKeyError: 'c'\n```");
        assert_eq!(file(r#"{"nbformat": 3, "worksheets": []}"#), None, "older formats stay raw");
        assert_eq!(file("not json"), None);
        assert_eq!(fenced("a ``` b", "py"), "````py\na ``` b\n````\n\n", "a fence in the source never ends the block");
    }

    #[test]
    fn a_notebook_diff_lists_changed_added_and_removed_cells_by_source() {
        let nb = |cells: Value| json!({"nbformat": 4, "cells": cells}).to_string();
        let old = nb(json!([{"cell_type": "code", "source": "a = 1\nb = 2", "outputs": []}, {"cell_type": "markdown", "source": "# Gone"}, {"cell_type": "code", "source": "same"}]));
        let new = nb(json!([{"cell_type": "code", "source": ["a = 1\n", "b = 3"], "outputs": [{"output_type": "stream", "text": "x"}]}, {"cell_type": "code", "source": "same"}, {"cell_type": "code", "source": "new()"}]));
        let lines = diff(&old, &new).expect("both parse").remove(0).lines;
        assert_eq!(lines, [" ── cell 1 · code · changed", " a = 1", "-b = 2", "+b = 3", " ── cell 2 · markdown · removed", "-# Gone", " ── cell 3 · code · added", "+new()"]);
        assert_eq!(diff("", &new).map(|h| h[0].lines.len()), Some(7), "a new notebook is all added cells");
        assert_eq!(diff("{\"cells\": [", &new), None, "a half notebook falls back to the JSON diff");
        assert_eq!(diff(&new, &new).map(|h| h[0].lines.clone()), Some(vec![" no cell source changed".to_string()]));
    }

    #[test]
    fn a_notebook_edit_shows_its_mode_cell_and_new_source() {
        let edit_of = |v: Value| edit(&v);
        assert_eq!(edit_of(json!({"notebook_path": "a.ipynb", "cell_id": "c2", "new_source": "x = 1", "cell_type": "code", "edit_mode": "replace"})), "**Replace · cell c2 · code**\n\n```python\nx = 1\n```");
        assert_eq!(edit_of(json!({"notebook_path": "a.ipynb", "new_source": "## Notes", "cell_type": "markdown", "edit_mode": "insert"})), "**Insert · markdown**\n\n## Notes");
        assert_eq!(edit_of(json!({"notebook_path": "a.ipynb", "cell_id": "c2", "new_source": "", "edit_mode": "delete"})), "**Delete · cell c2**");
    }
}
