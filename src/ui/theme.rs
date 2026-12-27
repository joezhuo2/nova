pub const fn veil(color: [f32; 4], alpha: f32) -> [f32; 4] {
    [color[0], color[1], color[2], alpha]
}

pub fn blend(from: [u8; 4], to: [u8; 4], t: f32) -> [u8; 4] {
    std::array::from_fn(|i| (from[i] as f32 + (to[i] as f32 - from[i] as f32) * t).round() as u8)
}

pub const TEXT: [u8; 4] = [236, 238, 244, 255];
pub const DIM: [u8; 4] = [196, 198, 204, 255];
pub const FAINT: [u8; 4] = [165, 167, 173, 255];

pub const S4: f32 = 4.0;
pub const S8: f32 = 8.0;
pub const S12: f32 = 12.0;
pub const S16: f32 = 16.0;
pub const S24: f32 = 24.0;
pub const S32: f32 = 32.0;
pub const ROW_LIST: f32 = 28.0;
pub const ROW: f32 = 32.0;
pub const ROW_HEAD: f32 = 40.0;
pub const ROUND_CARD: f32 = 14.0;
pub const ROUND_TIP: f32 = 10.0;
pub const ROUND: f32 = 7.0;
pub const CONTENT_W: f32 = 480.0;

const ACTION: [f32; 4] = [1.0, 0.195, 0.0103, 1.0];
pub const ACTION_FILL: [f32; 4] = [0.36, 0.075, 0.01, 1.0];
pub const PICKED: [f32; 4] = [0.9, 0.22, 0.03, 1.0];
pub const CARET: [f32; 4] = ACTION;
pub const FOCUS: [f32; 4] = veil(ACTION, 0.9);
pub const TAB_MARK: [f32; 4] = ACTION;

const HERE: [f32; 4] = [0.35, 0.55, 1.0, 1.0];
pub const SELECTED: [f32; 4] = veil(HERE, 0.2);
pub const RING: [f32; 4] = veil(HERE, 0.85);
pub const LIT: [u8; 4] = [160, 196, 255, 255];
pub const IN_USE: [f32; 4] = veil(HERE, 0.9);
#[cfg(windows)]
pub const PAGE_RING: &str = "rgb(59 130 246)";
#[cfg(windows)]
pub const PAGE_PIN: &str = "rgb(37 99 235)";
pub const PIN_FILL: [f32; 4] = [0.0185, 0.1248, 0.8308, 1.0];
pub const DROP: [f32; 4] = veil(HERE, 0.8);

pub const AMBER: [u8; 4] = [255, 200, 87, 255];
pub const RED: [u8; 4] = [255, 110, 98, 255];
pub const CAUTION: [u8; 4] = [255, 232, 150, 255];
pub const NOTE: [f32; 4] = [1.0, 0.72, 0.3, 0.12];
pub const FOUND: [f32; 4] = [1.0, 0.72, 0.3, 0.08];
pub const FOUND_NOW: [f32; 4] = veil(FOUND, 0.45);
pub const CLOSE_HOVER: [f32; 4] = [0.77, 0.17, 0.12, 0.9];

pub const ADDED: [u8; 4] = [140, 220, 170, 255];
pub const REMOVED: [u8; 4] = [255, 150, 165, 255];
const ADDED_FILL: [f32; 4] = [0.16, 0.8, 0.36, 1.0];
const REMOVED_FILL: [f32; 4] = [1.0, 0.22, 0.32, 1.0];
pub const ADD_BG: [f32; 4] = veil(ADDED_FILL, 0.06);
pub const DEL_BG: [f32; 4] = veil(REMOVED_FILL, 0.06);
pub const ADD_ON: [f32; 4] = veil(ADDED_FILL, 0.26);
pub const DEL_ON: [f32; 4] = veil(REMOVED_FILL, 0.26);

pub const CODE_QUOTED: [u8; 4] = [176, 224, 168, 255];
pub const CODE_NUMBER: [u8; 4] = [255, 200, 160, 255];
pub const CODE_KEYWORD: [u8; 4] = [196, 170, 255, 255];

pub const ULTRA_GLOW: [f32; 4] = [0.84, 0.667, 1.0, 1.0];
pub const ULTRA_TAIL: [f32; 4] = [0.62, 0.35, 1.0, 0.0];
pub const PALETTE: [(&str, u32); 8] = [
    ("Gold", 0xFFD36B),
    ("Orange", 0xFF8A3C),
    ("Sky", 0x9CC4FF),
    ("Frost", 0xEAF4FF),
    ("Slate", 0x8A8F98),
    ("Mint", 0x7FE3C4),
    ("Violet", 0xB69CFF),
    ("Pink", 0xFF8FC7),
];
pub const UNKNOWN_MODEL: u32 = 0x6F6F6F;
pub const CONTEXT_PARTS: [u32; 8] = [0x338CED, 0xE76624, 0x00A888, 0xD28E05, 0xE24D8B, 0x0AAC23, 0x9887EF, 0xEB6263];
pub const CONTEXT_OTHER: [f32; 4] = [0.4, 0.4, 0.4, 1.0];

pub const GROUND: [f32; 3] = [0.0137, 0.0130, 0.0123];
pub const RAISED: [f32; 3] = [0.0296, 0.0296, 0.0273];
pub const TILE: [f32; 3] = [0.0194, 0.0194, 0.0176];
pub const GLASS: [f32; 4] = [0.004, 0.004, 0.005, 0.62];
pub const POPUP: [f32; 4] = veil(GLASS, 0.92);
pub const BUBBLE: [f32; 4] = veil(SCRIM, 0.55);
pub const WELL: [f32; 4] = veil(SCRIM, 0.18);
pub const FLOAT: [f32; 4] = [0.045, 0.045, 0.05, 0.96];
pub const SCRIM: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
pub const HALO: [u8; 4] = [0, 0, 0, 255];
pub const BADGE: [f32; 4] = [0.8, 0.8, 0.8, 1.0];
pub const BADGE_TEXT: [u8; 4] = [13, 11, 12, 255];

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
pub const HOVER: [f32; 4] = veil(WHITE, 0.016);
pub const KEY: [f32; 4] = veil(WHITE, 0.03);
pub const KEY_HOVER: [f32; 4] = veil(WHITE, 0.08);
pub const TAB: [f32; 4] = veil(WHITE, 0.045);
pub const MINE: [f32; 4] = veil(WHITE, 0.03);
pub const MARKED: [f32; 4] = veil(WHITE, 0.1);
pub const TOKEN: [f32; 4] = veil(WHITE, 0.09);
pub const TRACK: [f32; 4] = veil(WHITE, 0.06);
pub const RING_TRACK: [f32; 4] = veil(WHITE, 0.1);
pub const UNUSED: [f32; 4] = veil(WHITE, 0.12);
pub const SCROLL_CUE: [f32; 4] = veil(WHITE, 0.1);
pub const HAIR: [f32; 4] = veil(WHITE, 0.08);
pub const BORDER: [f32; 4] = veil(WHITE, 0.045);
pub const POPUP_EDGE: [f32; 4] = veil(WHITE, 0.03);
pub const HAIRLINE: [f32; 4] = [0.32, 0.32, 0.32, 0.0];
pub const PILL_EDGE: [f32; 4] = [0.09, 0.09, 0.085, 1.0];
pub const EDGE_HOVER: [f32; 4] = veil(WHITE, 0.12);
pub const LINK_LINE: [f32; 4] = veil(WHITE, 0.3);
pub const SASH: [f32; 4] = veil(WHITE, 0.16);
pub const SASH_HELD: [f32; 4] = veil(WHITE, 0.4);
pub const STEP_LINE: [f32; 4] = WHITE;
pub const ON: [f32; 4] = veil(WHITE, 0.9);
pub const ON_MARK: [u8; 4] = [10, 11, 14, 255];
pub const OFF_EDGE: [f32; 4] = veil(WHITE, 0.2);
pub const KNOB: [f32; 4] = WHITE;
pub const KNOB_EDGE: [f32; 4] = veil(SCRIM, 0.5);
pub const MOTE: [f32; 4] = WHITE;

pub const NOTE_TINTS: [u32; 5] = [0xC8D4FF, 0xBFE3FF, 0xD9CCFF, 0xC4EFE8, 0xE4D4F4];
pub const NOTE_NEW: u32 = 0xFFA24D;
pub const ORBIT_SKY: [f32; 4] = [0.001, 0.001, 0.003, 1.0];
pub const ORBIT_STAR: [f32; 4] = veil(WHITE, 0.35);
pub const ORBIT_STRANDS: [[f32; 4]; 5] = [[1.0, 0.72, 0.25, 1.0], [1.0, 0.45, 0.18, 1.0], [0.55, 0.75, 1.0, 1.0], [0.85, 0.92, 1.0, 1.0], [1.0, 0.72, 0.25, 1.0]];
pub const ORBIT_GLOW: [f32; 4] = [1.0, 0.7, 0.3, 0.12];
pub const ORBIT_CORE: [f32; 4] = [1.0, 0.86, 0.62, 1.0];
pub const SKETCH: [f32; 4] = WHITE;

pub const DIAGRAM_LIGHT: [&str; 9] = ["#2b2a27", "#ffffff", "#8f8b80", "#6b675e", "#c4bfb2", "#f0eee6", "#f5f3ec", "#fbf0d0", "#a88a3a"];
pub const DIAGRAM_DARK: [&str; 9] = ["#eceef4", "#1b1d23", "#5d6678", "#a3acbd", "#3d4452", "#22252c", "#16181d", "#2b2618", "#8a7440"];

#[cfg(test)]
mod tests {
    fn literal(line: &str) -> bool {
        let shape = ["EASE", "params:", "extra:", "rect:", "level("].iter().any(|k| line.contains(k));
        let hex = line.split("0x").skip(1).any(|r| r.chars().take_while(|c| c.is_ascii_hexdigit() || *c == '_').filter(|c| *c != '_').count() == 6) || line.split("\"#").skip(1).any(|r| r.chars().take_while(char::is_ascii_hexdigit).count() == 6);
        let mixed = |inner: &str| {
            let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
            let numbers = parts.iter().map_while(|p| p.parse::<f32>().ok()).filter(|n| (0.0..=255.0).contains(n)).count();
            (3..=4).contains(&parts.len()) && numbers >= 3 && !line.contains(&format!("[{inner}]."))
        };
        hex || (!shape && line.split('[').skip(1).filter_map(|r| r.split(']').next()).any(mixed))
    }

    #[test]
    fn every_colour_in_the_interface_is_named_in_the_theme() {
        for bad in ["ui.fill(r, 0.0, [1.0, 1.0, 1.0, 0.1]);", "const LINK: [u8; 4] = [170, 210, 255, 255];", "(\"Gold\", 0xFFD36B),", "[0.0, 0.0, 0.0, if hot { 0.7 } else { 0.5 }]", "[\"#eceef4\", \"#1b1d23\"]"] {
            assert!(literal(bad), "{bad}");
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut found = Vec::new();
        for file in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()) {
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".rs") || ["theme.rs", "tint.rs", "orb.rs"].contains(&name.as_str()) {
                continue;
            }
            let text = std::fs::read_to_string(&file).unwrap();
            let code = text.split("#[cfg(test)]").next().unwrap();
            found.extend(code.lines().enumerate().filter(|l| literal(l.1)).map(|(i, l)| format!("{name}:{}: {}", i + 1, l.trim())));
        }
        assert!(found.is_empty(), "name these in ui/theme.rs:\n{}", found.join("\n"));
    }
}
