use std::path::{Component, Path};

pub struct Field {
    pub id: &'static str,
    pub name: &'static str,
    pub ghost: &'static str,
    pub group: usize,
}

const fn field(group: usize, id: &'static str, name: &'static str, ghost: &'static str) -> Field {
    Field { id, name, ghost, group }
}

pub const GROUPS: [&str; 4] = ["Fonts", "Colours", "Layout", "Look"];

pub const FIELDS: [Field; 15] = [
    field(0, "heading_font", "Heading font", "Inter Tight"),
    field(0, "body_font", "Body font", "Inter"),
    field(0, "code_font", "Code font", "JetBrains Mono"),
    field(0, "type_scale", "Type scale", "12, 14, 16, 20, 28 px"),
    field(1, "accent", "Accent colour", "#FF7A1A"),
    field(1, "background", "Background colour", "#0D0B0C"),
    field(1, "text", "Text colour", "#F4F1EE"),
    field(1, "colours", "More colours", "success #22C55E, danger #EF4444"),
    field(2, "spacing", "Spacing scale", "4, 8, 12, 16, 24, 32 px"),
    field(2, "radius", "Corner radius", "8 px, 14 px on cards"),
    field(3, "components", "Component library", "shadcn/ui with Tailwind"),
    field(3, "icons", "Icons", "Lucide"),
    field(3, "motion", "Motion", "150 ms, ease out, no bounce"),
    field(3, "themes", "Light and dark", "Both, dark first"),
    field(3, "notes", "Notes", "Anything else that matters to you"),
];
pub const NOTES: usize = FIELDS.len() - 1;
const MORE: usize = 7;
const SHORT: usize = 200;
const LONG: usize = 2000;

const HEAD: &str = "# Design preferences
How the user likes interfaces to look. Use this only when you design or change one, and skip it for any other task. What the user asks for comes first, then the project's own design rules and the components and tokens it already has, then these preferences.";

pub type Fields = [String; FIELDS.len()];

pub fn most(k: usize) -> usize {
    if k == NOTES { LONG } else { SHORT }
}

pub fn single(k: usize) -> bool {
    FIELDS.get(k).is_some_and(|f| f.group == 1) && k != MORE
}

pub fn clean(k: usize, text: &str) -> String {
    let text: String = text.replace("\r\n", "\n").replace('\t', " ").chars().filter(|c| *c == '\n' || !c.is_control()).collect();
    let text = if k == NOTES { text } else { text.split_whitespace().collect::<Vec<_>>().join(" ") };
    text.trim().chars().take(most(k)).collect::<String>().trim_end().into()
}

pub fn rgb(text: &str) -> Option<u32> {
    let text = text.trim().to_ascii_lowercase();
    if let Some(hex) = text.strip_prefix('#') {
        let wide: String = if matches!(hex.len(), 3 | 4) { hex.chars().flat_map(|c| [c, c]).collect() } else { hex.into() };
        return (matches!(wide.len(), 6 | 8) && wide.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u32::from_str_radix(&wide[..6], 16).ok())?;
    }
    let (kind, inner) = text.strip_suffix(')')?.split_once('(')?;
    let parts: Vec<&str> = inner.split([',', ' ', '/']).filter(|p| !p.is_empty()).collect();
    if !matches!(parts.len(), 3 | 4) {
        return None;
    }
    let share = |p: &str| p.strip_suffix('%')?.parse::<f32>().ok().filter(|n| (0.0..=100.0).contains(n)).map(|n| n / 100.0);
    let pack = |c: [f32; 3]| c.iter().fold(0, |all, v| all << 8 | (v * 255.0).round() as u32);
    match kind {
        "rgb" | "rgba" => {
            let part = |p: &str| share(p).or_else(|| p.parse::<f32>().ok().filter(|n| (0.0..=255.0).contains(n)).map(|n| n / 255.0));
            Some(pack([part(parts[0])?, part(parts[1])?, part(parts[2])?]))
        }
        "hsl" | "hsla" => {
            let hue = parts[0].trim_end_matches("deg").parse::<f32>().ok().filter(|h| h.is_finite())?.rem_euclid(360.0) / 30.0;
            let (s, l) = (share(parts[1])?, share(parts[2])?);
            let at = |n: f32| {
                let k = (n + hue) % 12.0;
                l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
            };
            Some(pack([at(0.0), at(8.0), at(4.0)]))
        }
        _ => None,
    }
}

pub fn colours(k: usize, value: &str) -> Vec<(String, Option<u32>)> {
    if FIELDS.get(k).is_none_or(|f| f.group != 1) || value.is_empty() {
        return Vec::new();
    }
    if k != MORE {
        return vec![(value.into(), rgb(value))];
    }
    let mut depth = 0i32;
    let pieces = value.split(|c| {
        depth += (c == '(') as i32 - (c == ')') as i32;
        matches!(c, ',' | ';') && depth <= 0
    });
    let token = |t: &str| rgb(&t[..if t.starts_with('#') { t.find([' ', ':']) } else { t.find(')').map(|i| i + 1) }.unwrap_or(t.len())]);
    let read = |p: &str| ["#", "rgb", "hsl"].iter().flat_map(|m| p.match_indices(m)).find_map(|(at, _)| token(&p[at..]));
    pieces.map(str::trim).filter(|p| !p.is_empty()).map(|p| (p.into(), read(p))).collect()
}

pub fn merge(global: Option<&Fields>, own: Option<&Fields>) -> Fields {
    let of = |f: Option<&Fields>, k: usize| f.map(|f| f[k].clone()).filter(|v| !v.is_empty());
    std::array::from_fn(|k| of(own, k).or_else(|| of(global, k)).unwrap_or_default())
}

pub fn inside(folder: &Path, typed: &str) -> Option<String> {
    let typed = Path::new(typed.trim_matches(|c: char| c.is_whitespace() || c == '"' || c == '\''));
    let known = if typed.is_absolute() { Some(folder).filter(|f| crate::config::under(f, typed))?.components().count() } else { 0 };
    let parts: Option<Vec<String>> = typed.components().skip(known).filter(|c| *c != Component::CurDir).map(|c| if let Component::Normal(n) = c { Some(n.to_string_lossy().into_owned()) } else { None }).collect();
    parts.filter(|p| !p.is_empty()).map(|p| p.join("/"))
}

pub fn text(fields: &Fields, file: Option<&str>) -> String {
    let mut lines: Vec<String> = file.map(|f| format!("- Design file: read `{f}` before you design anything, if it is there. It wins over the rest of this list.")).into_iter().collect();
    for (k, (f, value)) in FIELDS.iter().zip(fields).enumerate() {
        let value = if f.group == 1 { colours(k, value).into_iter().filter(|c| c.1.is_some()).map(|c| c.0).collect::<Vec<_>>().join(", ") } else { value.replace('\n', "\n  ") };
        if !value.is_empty() {
            lines.push(format!("- {}: {value}", f.name));
        }
    }
    if lines.is_empty() { String::new() } else { format!("{HEAD}\n{}", lines.join("\n")) }
}

pub fn read(table: Option<&toml::Value>) -> Fields {
    std::array::from_fn(|k| table.and_then(|t| t.get(FIELDS[k].id)).and_then(toml::Value::as_str).map_or(String::new(), |v| clean(k, v)))
}

pub fn write(fields: &Fields) -> Option<toml::Value> {
    let table: toml::Table = FIELDS.iter().zip(fields).filter(|f| !f.1.is_empty()).map(|(f, v)| (f.id.to_string(), toml::Value::String(v.clone()))).collect();
    (!table.is_empty()).then_some(toml::Value::Table(table))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(values: &[(usize, &str)]) -> Fields {
        let mut f = Fields::default();
        values.iter().for_each(|(k, v)| f[*k] = clean(*k, v));
        f
    }

    #[test]
    fn a_project_value_wins_and_an_empty_one_takes_the_global_value() {
        let (global, own) = (filled(&[(0, "Inter"), (4, "#ff7a1a")]), filled(&[(4, "#00f"), (11, "Lucide")]));
        assert_eq!(merge(Some(&global), Some(&own)), filled(&[(0, "Inter"), (4, "#00f"), (11, "Lucide")]));
        assert_eq!(merge(None, Some(&own)), own);
        assert_eq!(merge(Some(&global), None), global);
    }

    #[test]
    fn only_filled_fields_are_said_and_nothing_at_all_when_empty() {
        assert_eq!(text(&Fields::default(), None), "");
        assert_eq!(text(&filled(&[(4, "sunset"), (7, "nope, also no")]), None), "", "what is not a colour is kept but not sent");
        let said = text(&filled(&[(1, "Inter"), (7, "#22c55e ok, danger, warn rgb(255, 200, 87), hsl(0 100% 50%): bad"), (NOTES, "Calm.\nNo \"cards\" 🎨")]), Some("docs/DESIGN.md"));
        assert_eq!(said.strip_prefix(HEAD).unwrap(), "\n- Design file: read `docs/DESIGN.md` before you design anything, if it is there. It wins over the rest of this list.\n- Body font: Inter\n- More colours: #22c55e ok, warn rgb(255, 200, 87), hsl(0 100% 50%): bad\n- Notes: Calm.\n  No \"cards\" 🎨");
        assert!(text(&Fields::default(), Some("DESIGN.md")).contains("`DESIGN.md`"));
    }

    #[test]
    fn colours_are_read_as_hex_rgb_or_hsl_and_anything_else_is_refused() {
        for (given, want) in [("#F80", 0xFF8800), ("#ff7a1a", 0xFF7A1A), ("#ff7a1acc", 0xFF7A1A), ("rgb(255, 122, 26)", 0xFF7A1A), ("rgb(100% 0% 0% / 50%)", 0xFF0000), ("hsl(120 100% 50%)", 0x00FF00), ("hsl(-120deg, 100%, 50%)", 0x0000FF)] {
            assert_eq!(rgb(given), Some(want), "{given}");
        }
        for bad in ["", "#", "#12", "#ggg", "#ééé", "red", "rgb(1,2)", "rgb(300,0,0)", "rgb(nan,0,0)", "hsl(inf 1% 1%)", "hsl(10 20 30)", "rgb(", ")"] {
            assert_eq!(rgb(bad), None, "{bad}");
        }
    }

    #[test]
    fn odd_input_is_cut_and_cleaned() {
        assert_eq!(clean(0, "  Inter\r\n\0 Tight\u{7}\t"), "Inter Tight");
        assert_eq!(clean(NOTES, "a\r\nb\0\n"), "a\nb");
        assert_eq!((clean(0, &"é".repeat(5000)).chars().count(), clean(NOTES, &"🎨".repeat(5000)).chars().count()), (SHORT, LONG));
    }

    #[test]
    fn a_design_file_stays_inside_the_project() {
        let folder = std::env::temp_dir().join("api");
        assert_eq!(inside(&folder, " ./docs/DESIGN.md ").as_deref(), Some("docs/DESIGN.md"));
        assert_eq!(inside(&folder, &folder.join("DESIGN.md").to_string_lossy()).as_deref(), Some("DESIGN.md"));
        assert_eq!(inside(&folder, &format!("\"{}\"", folder.join("docs").join("DESIGN.md").display())).as_deref(), Some("docs/DESIGN.md"), "Copy as path adds quotes");
        assert_eq!(inside(&folder, &folder.join("DESIGN.md").to_string_lossy().to_uppercase()).is_some(), cfg!(windows));
        for bad in ["", ".", "\"\"", "../DESIGN.md", "a/../../b", &std::env::temp_dir().join("other.md").to_string_lossy()] {
            assert_eq!(inside(&folder, bad), None, "{bad}");
        }
    }
}
