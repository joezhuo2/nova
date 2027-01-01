mod anim;
mod orb;
pub mod ask;
pub mod bar;
mod diagram;
pub mod editor;
pub mod input;
pub mod inspect;
pub mod markdown;
mod math;
mod app_view;
mod artifacts;
mod preview_tab;
pub mod chrome_view;
pub mod simulator_view;
pub mod media;
pub mod render;
mod nest;
mod pace;
pub mod run_box;
mod sessions;
pub use app_view::{Embed, Slot};
pub use sessions::deleted as deleted_notice;
pub mod syntax;
pub mod history;
mod icons;
mod draft;
mod draft_card;
mod marks;
mod quote;
mod timeline;
mod goal_row;
mod term_view;
mod theme;
pub mod tint;

pub use input::path_text;
pub use theme::*;

use glam::Vec2;
use glyphon::cosmic_text::{Feature, FeatureTag, FontFeatures, Motion};
use glyphon::{Attrs,Buffer, Color, Cursor, Family, FontSystem, Metrics, Shaping, SwashCache, TextArea, TextBounds, Weight};
use crate::privacy;
use input::TextInput;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hash, Hasher};
use winit::keyboard::{ModifiersState, NamedKey};

const BEAM_SECONDS: f32 = 3.0;
const RAW: f32 = 1.0;
const CARD_GLASS: f32 = 4.0;
const HINT_DELAY: f32 = 0.45;
/// How long after a tooltip hides the next one shows at once, without its delay and fade.
const HINT_WARM: f32 = 0.5;
const HINT_FADE: f32 = 0.12;
const FADE_STEPS: usize = 8;
const FREED: usize = 16;
const KEPT: f64 = 20.0;
const FREE_BUDGET: std::time::Duration = std::time::Duration::from_millis(1);
const SCROLL_RATE: f32 = 5.0;
pub const LINE: f32 = 1.3;
pub const CAPTION: f32 = 32.0;
const MENU_ROWS: usize = 8;
const MENU_FLOOR: usize = 5;
pub const RULE: &str = "\u{1}";
pub const HEAD: char = '\u{2}';

const FONTS: [&[u8]; 4] = [
    include_bytes!("../../assets/fonts/Inter.ttf"),
    include_bytes!("../../assets/fonts/Inter-Italic.ttf"),
    include_bytes!("../../assets/fonts/Literata.ttf"),
    include_bytes!("../../assets/fonts/NovaIcons.ttf"),
];

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Text,
    Label,
    Strong,
    Tag,
    Title,
    Icon,
    Mono,
}

pub fn attrs(font: Font) -> Attrs<'static> {
    let a = Attrs::new().family(Family::Name(match font {
        Font::Text | Font::Label | Font::Strong | Font::Tag => "Inter",
        Font::Title => "Literata",
        Font::Icon => ICON_FONT.get().copied().unwrap_or(ICON_FONTS[0]),
        Font::Mono => MONO_FONT.get().copied().unwrap_or(MONO_FONTS[0]),
    }));
    match font {
        Font::Label => a.weight(Weight::MEDIUM),
        Font::Strong => a.weight(Weight::SEMIBOLD),
        Font::Tag => a.weight(Weight::MEDIUM).letter_spacing(0.08),
        _ => a,
    }
}

fn runs(text: &str, font: Font) -> Vec<(&str, Attrs<'static>)> {
    let plain = attrs(font);
    if font == Font::Icon && text == FEATHER {
        return vec![(text, plain.family(Family::Name(ICON_FONTS[2])))];
    }
    if !matches!(font, Font::Text | Font::Label | Font::Strong) {
        return vec![(text, plain)];
    }
    let tabular = plain.clone().font_features(FontFeatures { features: vec![Feature { tag: FeatureTag::new(b"tnum"), value: 1 }] });
    let icon = attrs(Font::Icon);
    let kind = |c: char| if is_icon(c) { 2 } else { c.is_whitespace() as u8 };
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    chars
        .chunk_by(|a, b| kind(a.1) == kind(b.1))
        .map(|c| {
            let run = &text[c[0].0..c[0].0 + c.iter().map(|x| x.1.len_utf8()).sum::<usize>()];
            (run, if is_icon(c[0].1) { icon.clone() } else if run.contains(|c: char| c.is_ascii_digit()) { tabular.clone() } else { plain.clone() })
        })
        .collect()
}

fn is_icon(c: char) -> bool {
    ('\u{E000}'..='\u{F8FF}').contains(&c)
}

pub const FEATHER: &str = "\u{F8F0}";
const ICON_FONTS: [&str; 3] = ["Segoe Fluent Icons", "Segoe MDL2 Assets", "Nova Icons"];
static ICON_FONT: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
const MONO_FONTS: [&str; 8] = ["Cascadia Mono", "Consolas", "Menlo", "SF Mono", "DejaVu Sans Mono", "Liberation Mono", "Noto Sans Mono", "Ubuntu Mono"];
static MONO_FONT: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

fn icon_font(installed: impl Fn(&str) -> bool) -> &'static str {
    ICON_FONTS.into_iter().find(|f| installed(f)).unwrap_or(ICON_FONTS[2])
}

fn fonts() -> FontSystem {
    let mut fonts = FontSystem::new();
    for data in FONTS {
        fonts.db_mut().load_font_source(glyphon::fontdb::Source::Binary(std::sync::Arc::new(data)));
    }
    let has = |name: &str| fonts.db().faces().any(|f| f.families.iter().any(|(n, _)| n == name));
    ICON_FONT.get_or_init(|| icon_font(has));
    // code and the terminal need fixed-width cells, so any monospaced face beats the default font
    let any_mono = || fonts.db().faces().find(|f| f.monospaced).and_then(|f| f.families.first()).map(|f| &*f.0.clone().leak());
    MONO_FONT.get_or_init(|| MONO_FONTS.into_iter().find(|f| has(f)).or_else(any_mono).unwrap_or(MONO_FONTS[0]));
    fonts
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }

    pub fn intersect(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = ((self.x + self.w).min(o.x + o.w), (self.y + self.h).min(o.y + o.h));
        Rect::new(x, y, (r - x).max(0.0), (b - y).max(0.0))
    }

    pub fn toward(&self, o: &Rect, t: f32) -> Rect {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Rect::new(mix(self.x, o.x), mix(self.y, o.y), mix(self.w, o.w), mix(self.h, o.h))
    }

    pub fn within(&self, o: &Rect) -> bool {
        let e = 0.01;
        self.x >= o.x - e && self.y >= o.y - e && self.x + self.w <= o.x + o.w + e && self.y + self.h <= o.y + o.h + e
    }

    pub fn overlaps(&self, o: &Rect) -> bool {
        let i = self.intersect(o);
        i.w > 0.0 && i.h > 0.0
    }

    pub fn minus(&self, o: &Rect) -> Vec<Rect> {
        let i = self.intersect(o);
        if i.w <= 0.0 || i.h <= 0.0 {
            return vec![*self];
        }
        let (r, b) = (self.x + self.w, self.y + self.h);
        let parts = [
            Rect::new(self.x, self.y, self.w, i.y - self.y),
            Rect::new(self.x, i.y + i.h, self.w, b - i.y - i.h),
            Rect::new(self.x, i.y, i.x - self.x, i.h),
            Rect::new(i.x + i.w, i.y, r - i.x - i.w, i.h),
        ];
        parts.into_iter().filter(|p| p.w > 0.0 && p.h > 0.0).collect()
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Key {
    Named(NamedKey),
    /// A character pressed with Ctrl or Alt, named by `chord`.
    Shortcut(String),
    Text(String),
    /// Text an input method is composing: shown at the caret and replaced by the next one or by the committed text.
    Preedit(String),
}

pub fn chord(mods: ModifiersState, key: &str) -> String {
    let held = [(mods.control_key(), "Ctrl+"), (mods.alt_key(), "Alt+"), (mods.shift_key(), "Shift+")];
    let key = if key.chars().count() == 1 { key.to_uppercase() } else { key.to_string() };
    held.iter().filter(|h| h.0).map(|h| h.1).collect::<String>() + &key
}

/// One accessibility node, rebuilt every frame alongside the draw list.
pub struct Access {
    pub key: String,
    pub role: accesskit::Role,
    pub label: String,
    pub value: Option<String>,
    pub rect: Rect,
}

#[derive(Default)]
pub struct Input {
    pub cursor: Option<Vec2>,
    pub down: bool,
    pub pressed: bool,
    pub secondary: bool,
    pub double: bool,
    pub moved: bool,
    pub scroll: f32,
    pub pan: f32,
    pub keys: Vec<Key>,
    pub mods: ModifiersState,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Quad {
    rect: [f32; 4],
    color: [f32; 4],
    border: [f32; 4],
    params: [f32; 4],
    extra: [f32; 4],
}

type TextKey = u64;
pub type FastMap<K, V> = HashMap<K, V, foldhash::fast::RandomState>;
pub type FastSet<K> = std::collections::HashSet<K, foldhash::fast::RandomState>;
pub type Keyed<V> = FastMap<TextKey, V>;

pub const THUMB: u32 = 128;
pub const THUMB_SLOTS: usize = 16;

#[derive(Default)]
pub struct Thumbs {
    slots: Vec<(std::path::PathBuf, [f32; 2], f32)>,
    failed: std::collections::HashSet<std::path::PathBuf>,
    pub pending: Vec<(usize, Vec<u8>)>,
}

fn thumbnail(path: &std::path::Path) -> Option<(Vec<u8>, [f32; 2])> {
    let img = image::open(path).ok()?.thumbnail(THUMB, THUMB).to_rgba8();
    let (w, h) = img.dimensions();
    let mut slot = vec![0u8; (THUMB * THUMB * 4) as usize];
    for (y, row) in img.as_raw().chunks((w * 4) as usize).enumerate() {
        let at = y * (THUMB * 4) as usize;
        slot[at..at + row.len()].copy_from_slice(row);
    }
    Some((slot, [w as f32 / THUMB as f32, h as f32 / THUMB as f32]))
}

struct Cached {
    buffer: Buffer,
    size: Vec2,
    used: bool,
}

struct Tall {
    h: f32,
    keys: Vec<TextKey>,
    doc: Option<TextKey>,
    used: bool,
    near: f64,
    pictured: Option<u64>,
}

#[derive(Clone, Copy)]
enum Src {
    Label(TextKey),
    Input(usize),
}

#[derive(Clone, Copy)]
struct TextItem {
    src: Src,
    pos: Vec2,
    clip: Rect,
    color: [u8; 4],
    sweep: f32,
}

struct Grid {
    key: String,
    anchor: (usize, usize),
    head: (usize, usize),
    dragging: bool,
}

struct Selection {
    span: Option<(quote::Spot, quote::Spot)>,
    slid: usize,
    placed: bool,
    key: TextKey,
    at: (i32, i32),
    anchor: Cursor,
    head: Cursor,
    dragging: bool,
    word: Option<(Cursor, Cursor)>,
}

#[derive(Default)]
pub struct Scroll {
    pos: f32,
    target: f32,
    content: f32,
    wide: f32,
    anchor: Option<(u64, usize, f32)>,
}

#[derive(Default)]
pub struct Menu {
    pub sel: usize,
    pub closing: bool,
    /// Lines the menu's right edge up with its anchor's, for buttons at the right of a card.
    pub right: bool,
    /// Rows show their name only and the description as a tooltip beside the row.
    pub tips: bool,
    pub free: bool,
    /// A count pill at the right end of one row, as (row, count), so a count on the menu's button says where it comes from.
    pub badge: Option<(usize, usize)>,
    pub locked: Vec<usize>,
    pub keys: Vec<String>,
    pub pins: Vec<Option<bool>>,
    pub pin: Option<usize>,
    pub rows: usize,
    pub rect: Rect,
    t: f32,
    scroll: f32,
    target: f32,
    lit: anim::Glide,
}

impl Menu {
    /// Where the highlight is on its way to `to`: it glides after the pointer, and is there at once for keys or a menu just opened.
    fn glide(&mut self, to: f32, pointer: bool, dt: f32) -> f32 {
        self.lit.follow(to, pointer && self.t > 0.5, dt)
    }
}

pub struct Ui {
    pub input: Input,
    pub size: Vec2,
    pub scale: f32,
    pub dt: f32,
    pub passed: f32,
    pub live: bool,
    pub time: f32,
    pub clock: f64,
    pulses: Vec<anim::Pulse>,
    swift: bool,
    ribbon: (f32, Vec<orb::Dot>),
    pub inputs: Vec<TextInput>,
    pub access: Vec<Access>,
    pub ring: Option<String>,
    pub ring_held: Option<String>,
    corners: Vec<(Rect, f32)>,
    pub spare_tab: bool,
    scope: Option<std::ops::Range<usize>>,
    pub reduced: bool,
    pub contrast: bool,
    pub flat: f32,
    pub light: f32,
    pub snap: bool,
    pub wipe: Option<(Vec2, f32)>,
    pub alpha: f32,
    pub cover: Vec<Rect>,
    pub thumbs: Thumbs,
    pub media: media::Media,
    /// Quads that sample a media texture instead of the thumbnail strip, with the texture's key.
    pub textured: Vec<(u32, u64)>,
    /// Diagram blocks switched to show their source.
    sources: std::collections::HashSet<TextKey>,
    hint: Option<(Rect, String)>,
    hint_side: bool,
    hint_from: Option<(Rect, f32)>,
    hint_last: Option<(Rect, String, bool)>,
    hint_lit: f32,
    hint_warm: f32,
    hint_quiet: Option<Rect>,
    hint_down: bool,
    pub floor: f32,
    menus: Vec<Rect>,
    open_menus: Vec<Rect>,
    held: Vec<Rect>,
    docs: Keyed<(std::rc::Rc<(Vec<markdown::Piece>, Vec<String>)>, bool)>,
    heights: Keyed<Tall>,
    last: Keyed<TextKey>,
    folds: Keyed<(f32, bool)>,
    laid: std::time::Duration,
    lay_budget: std::time::Duration,
    pub unsettled: bool,
    /// The address of a link that was clicked, for the shell to open.
    pub link: Option<String>,
    pub run: Option<run_box::Ask>,
    pub runs: Vec<run_box::RunBox>,
    pub wish: Option<run_box::Wish>,
    pub typing: Option<u64>,
    pub place: u64,
    pub runnable: bool,
    pub inside: bool,
    pub text_room: f32,
    /// The picture a click enlarged, shown over everything.
    pub viewer: Option<media::Viewer>,
    pub folder: Option<std::path::PathBuf>,
    pub offline: bool,
    /// The pinned-file mentions Nova put before the first prompt of the chat being drawn, left out of its messages.
    pub pins: String,
    pub steps_shut: bool,
    files: HashMap<std::path::PathBuf, (bool, f32)>,
    pub find: String,
    pub find_now: Option<usize>,
    pub find_seen: usize,
    pub find_at: Option<f32>,
    pub find_seek: f32,
    pub breathing: bool,
    pub hold: Option<(u64, f32)>,
    found: (String, HashMap<TextKey, usize>),
    /// Where the focused field's caret was drawn this frame, for the input method's candidate window.
    pub caret: Option<Rect>,
    writing: bool,
    pub wrote: bool,
    pub natives: Vec<(String, Rect, usize, f32)>,
    pub embeds: Vec<Embed>,
    pub slots: Vec<Slot>,
    pub drafts: draft_card::Drafts,
    pub preview: Option<(std::path::PathBuf, u32)>,
    pub goto: Option<(String, u32)>,
    pub kept: Vec<String>,
    pub keep: Option<String>,
    stats: HashMap<std::path::PathBuf, (artifacts::Stat, f32)>,
    stating: Option<std::sync::mpsc::Receiver<Vec<(std::path::PathBuf, artifacts::Stat)>>>,
    copied: Option<(TextKey, f32)>,
    typed_at: f32,
    selection: Option<Selection>,
    spot: Option<quote::Spot>,
    pub quoting: quote::Quoting,
    origin: Vec2,
    grid: Option<Grid>,
    fonts: FontSystem,
    swash: SwashCache,
    cache: Keyed<Cached>,
    quads: Vec<Quad>,
    texts: Vec<TextItem>,
    hits: Vec<Rect>,
    tweens: HashMap<String, (f32, bool)>,
    swaps: HashMap<String, anim::Swap>,
    counts: HashMap<String, anim::Count>,
    settling: Vec<(String, String)>,
    motes: Vec<anim::Mote>,
    seed: u32,
}

impl Menu {
    pub fn done(&self) -> bool {
        self.closing && self.t < 0.02
    }

    pub fn to_top(&mut self) {
        (self.sel, self.scroll, self.target) = (0, 0.0, 0.0);
    }
}

fn line_of<'a>(real: Option<&'a str>, i: usize, drawn: &'a str) -> &'a str {
    real.filter(|_| privacy::on()).and_then(|r| r.lines().nth(i)).filter(|l| l.len() == drawn.len()).unwrap_or(drawn)
}

fn part_of(real: Option<&str>, i: usize, drawn: &str, from: usize, to: usize) -> String {
    let part = drawn.get(from..to).unwrap_or_default();
    match real.filter(|_| privacy::on()).and_then(|r| r.lines().nth(i)) {
        Some(l) if l != drawn && l.len() == drawn.len() => l.get(from..to).unwrap_or_default().into(),
        Some(l) if l != drawn && (privacy::unmasked(drawn) != l || privacy::splits(drawn, from) || privacy::splits(drawn, to)) => String::new(),
        Some(l) if l != drawn => privacy::unmasked(part),
        _ => part.into(),
    }
}

fn selected_text(buffer: &Buffer, a: (usize, usize), b: (usize, usize), real: Option<&str>) -> String {
    let end = buffer.lines.last().map_or((0, 0), |l| (buffer.lines.len() - 1, l.text().len()));
    if let Some(real) = real.filter(|_| privacy::on() && a == (0, 0) && b == end) {
        return real.into();
    }
    let mut out = String::new();
    for (i, l) in buffer.lines.iter().enumerate().skip(a.0).take(b.0 + 1 - a.0) {
        let t = l.text();
        let from = if i == a.0 { a.1.min(t.len()) } else { 0 };
        let to = if i == b.0 { b.1.min(t.len()) } else { t.len() };
        out.push_str(&part_of(real, i, t, from, to));
        if i != b.0 {
            out.push('\n');
        }
    }
    out
}

fn word_at(text: &str, at: usize) -> (usize, usize) {
    if !text.is_char_boundary(at) {
        return (at, at);
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let start = text[..at].char_indices().rev().take_while(|c| word(c.1)).last().map_or(at, |c| c.0);
    let end = at + text[at..].char_indices().find(|c| !word(c.1)).map_or(text.len() - at, |c| c.0);
    (start, end)
}

fn find_spans(text: &str, query: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    if query.is_empty() {
        return spans;
    }
    let mut from = 0;
    for (i, _) in text.char_indices() {
        if i < from {
            continue;
        }
        let mut want = query.chars();
        let mut end = None;
        'scan: for (j, c) in text[i..].char_indices() {
            for l in c.to_lowercase() {
                if want.next() != Some(l) {
                    break 'scan;
                }
            }
            if want.as_str().is_empty() {
                end = Some(i + j + c.len_utf8());
                break;
            }
        }
        if let Some(e) = end {
            spans.push((i, e));
            from = e;
        }
    }
    spans
}

fn hasher() -> impl Hasher {
    static SEED: std::sync::LazyLock<foldhash::quality::RandomState> = std::sync::LazyLock::new(Default::default);
    SEED.build_hasher()
}

fn hash_of(what: impl Hash) -> TextKey {
    let mut hasher = hasher();
    what.hash(&mut hasher);
    hasher.finish()
}

fn extent(buffer: &Buffer, line: f32) -> Vec2 {
    buffer.layout_runs().fold(Vec2::new(0.0, line), |e, r| Vec2::new(e.x.max(r.line_w), e.y.max(r.line_top + r.line_height)))
}

fn code(item: &str) -> Font {
    if item.starts_with(['/', '@']) { Font::Mono } else { Font::Text }
}

/// Splits an icon glyph off the front of a menu row's name.
fn lead_icon(name: &str) -> (Option<&str>, &str) {
    match name.chars().next() {
        Some(c) if is_icon(c) => (Some(&name[..c.len_utf8()]), name[c.len_utf8()..].trim_start()),
        _ => (None, name),
    }
}

const TAB_STOPS: [accesskit::Role; 15] = {
    use accesskit::Role::*;
    [Button, CheckBox, ComboBox, Tab, RadioButton, MenuItem, ListItem, TreeItem, Link, ColorWell, Slider, TextInput, SearchInput, MultilineTextInput, PasswordInput]
};

fn reading_order(rects: &[Rect]) -> Vec<usize> {
    let mid = |i: usize| rects[i].y + rects[i].h * 0.5;
    let mut order: Vec<usize> = (0..rects.len()).collect();
    order.sort_by(|&a, &b| mid(a).total_cmp(&mid(b)));
    order.chunk_by_mut(|&a, &b| mid(b) - mid(a) <= rects[a].h.min(rects[b].h) * 0.5).for_each(|row| row.sort_by(|&a, &b| rects[a].x.total_cmp(&rects[b].x)));
    order
}

fn hint_rect(screen: Vec2, anchor: Rect, size: Vec2, side: bool, gap: f32, margin: f32) -> Rect {
    let (w, h) = (size.x, size.y);
    let (right, left) = (anchor.x + anchor.w + gap, anchor.x - gap - w);
    if side {
        if right + w <= screen.x || left >= 0.0 {
            let y = (anchor.y + (anchor.h - h) * 0.5).min(screen.y - h - margin).max(margin).round();
            return Rect::new(if right + w <= screen.x { right } else { left }, y, w, h);
        }
        let y = if anchor.y + h <= screen.y - margin { anchor.y } else { (anchor.y + anchor.h - h).max(margin) };
        return Rect::new((anchor.x + anchor.w - w - gap).min(screen.x - w - margin).max(margin).round(), y.round(), w, h);
    }
    let x = (anchor.x + (anchor.w - w) * 0.5).min(screen.x - w - margin).max(margin).round();
    let above = anchor.y - h - gap;
    Rect::new(x, if above < 0.0 { anchor.y + anchor.h + gap } else { above }, w, h)
}

pub fn wheeled(pos: f32, target: f32, by: f32) -> f32 {
    by + if by * (target - pos) < 0.0 { pos } else { target }
}

pub fn ease(value: &mut f32, target: f32, rate: f32, dt: f32) {
    *value += (target - *value) * (1.0 - (-rate * dt).exp());
}

impl Ui {
    pub fn new() -> Self {
        Self::with(fonts())
    }

    pub fn bare() -> Self {
        Self::with(FontSystem::new_with_locale_and_db("en-US".into(), glyphon::fontdb::Database::new()))
    }

    pub fn swap_fonts(&mut self, other: &mut Ui) {
        std::mem::swap(&mut self.fonts, &mut other.fonts);
    }

    fn with(fonts: FontSystem) -> Self {
        Ui {
            input: Input::default(),
            size: Vec2::ONE,
            scale: 1.0,
            dt: 0.0,
            passed: 0.0,
            live: false,
            time: 0.0,
            clock: 0.0,
            pulses: Vec::new(),
            swift: false,
            ribbon: (f32::NAN, Vec::new()),
            inputs: Vec::new(),
            access: Vec::new(),
            ring: None,
            ring_held: None,
            corners: Vec::new(),
            spare_tab: false,
            scope: None,
            reduced: false,
            contrast: false,
            flat: 0.0,
            light: 0.0,
            snap: false,
            wipe: None,
            alpha: 1.0,
            cover: Vec::new(),
            thumbs: Thumbs::default(),
            media: media::Media::default(),
            textured: Vec::new(),
            sources: std::collections::HashSet::new(),
            hint: None,
            hint_side: false,
            hint_from: None,
            hint_last: None,
            hint_lit: 0.0,
            hint_warm: f32::NEG_INFINITY,
            hint_quiet: None,
            hint_down: false,
            floor: 0.0,
            menus: Vec::new(),
            open_menus: Vec::new(),
            held: Vec::new(),
            docs: Keyed::default(),
            heights: Keyed::default(),
            last: Keyed::default(),
            folds: Keyed::default(),
            laid: std::time::Duration::ZERO,
            lay_budget: if cfg!(test) { std::time::Duration::MAX } else { std::time::Duration::from_millis(2) },
            unsettled: false,
            link: None,
            run: None,
            runs: Vec::new(),
            wish: None,
            typing: None,
            place: 0,
            runnable: false,
            inside: false,
            text_room: f32::INFINITY,
            viewer: None,
            folder: None,
            offline: false,
            pins: String::new(),
            steps_shut: false,
            files: HashMap::new(),
            find: String::new(),
            find_now: None,
            find_seen: 0,
            find_at: None,
            find_seek: f32::NEG_INFINITY,
            breathing: false,
            hold: None,
            found: (String::new(), HashMap::new()),
            caret: None,
            writing: false,
            wrote: false,
            natives: Vec::new(),
            embeds: Vec::new(),
            slots: Vec::new(),
            drafts: Default::default(),
            preview: None,
            goto: None,
            kept: Vec::new(),
            keep: None,
            stats: HashMap::new(),
            stating: None,
            copied: None,
            typed_at: 0.0,
            selection: None,
            spot: None,
            quoting: quote::Quoting::default(),
            origin: Vec2::ZERO,
            grid: None,
            fonts,
            swash: SwashCache::new(),
            cache: Keyed::default(),
            quads: Vec::new(),
            texts: Vec::new(),
            hits: Vec::new(),
            tweens: HashMap::new(),
            swaps: HashMap::new(),
            counts: HashMap::new(),
            settling: Vec::new(),
            motes: Vec::new(),
            seed: 0x9E37_79B9,
        }
    }

    pub fn begin(&mut self, size: Vec2, scale: f32, dt: f32) {
        (self.size, self.scale, self.dt, self.passed, self.live) = (size, scale, dt, dt, false);
        self.time += dt;
        self.clock += dt as f64;
        self.pulses.clear();
        (self.breathing, self.swift) = (false, false);
        (self.unsettled, self.laid) = (false, std::time::Duration::ZERO);
        if self.input.pressed && !self.input.cursor.is_some_and(|p| self.open_menus.iter().any(|m| m.contains(p))) {
            self.selection = None;
            self.grid = None;
        }
        self.selection.iter_mut().for_each(|s| s.placed = false);
        self.pass_double();
        self.selection_keys();
        self.media.poll(self.time);
        self.quads.clear();
        self.textured.clear();
        self.texts.clear();
        self.hits.clear();
        self.access.clear();
        self.settling.clear();
        self.corners.clear();
        (self.scope, self.spare_tab) = (None, false);
        self.menus.clear();
        self.held = std::mem::take(&mut self.open_menus);
        self.natives.clear();
        self.embeds.clear();
        (self.origin, self.caret) = (Vec2::ZERO, None);
        self.wrote = std::mem::take(&mut self.writing);
    }

    /// Shift with the arrows, Home or End moves the end of a selection made in a label (Ctrl by words); typing hands the keys back to the text field.
    fn selection_keys(&mut self) {
        let Some(s) = self.selection.as_mut().filter(|s| !s.dragging) else { return };
        if self.input.keys.iter().any(|k| matches!(k, Key::Text(_) | Key::Preedit(_))) {
            return self.selection = None;
        }
        let (shift, ctrl) = (self.input.mods.shift_key(), self.input.mods.control_key());
        let Some(label) = self.cache.get_mut(&s.key).filter(|_| shift) else { return };
        let fonts = &mut self.fonts;
        self.input.keys.retain(|k| {
            let motion = match k {
                Key::Named(NamedKey::ArrowLeft) => if ctrl { Motion::LeftWord } else { Motion::Left },
                Key::Named(NamedKey::ArrowRight) => if ctrl { Motion::RightWord } else { Motion::Right },
                Key::Named(NamedKey::ArrowUp) => Motion::Up,
                Key::Named(NamedKey::ArrowDown) => Motion::Down,
                Key::Named(NamedKey::Home) => if ctrl { Motion::BufferStart } else { Motion::Home },
                Key::Named(NamedKey::End) => if ctrl { Motion::BufferEnd } else { Motion::End },
                _ => return true,
            };
            if let Some((to, _)) = label.buffer.cursor_motion(fonts, s.head, None, motion) {
                s.head = to;
            }
            false
        });
    }

    pub fn describe(&mut self, key: impl Into<String>, role: accesskit::Role, label: impl Into<String>, rect: Rect) {
        let label = label.into();
        let label = match privacy::shown(&label) {
            std::borrow::Cow::Owned(hidden) => hidden,
            _ => label,
        };
        self.access.push(Access { key: key.into(), role, label, value: None, rect });
    }

    pub fn scope(&mut self, from: usize, top: bool) {
        if top || self.scope.is_none() {
            self.scope = Some(from..self.access.len());
        }
    }

    pub fn tab_stops(&self) -> Vec<&Access> {
        let Some(scope) = self.scope.clone() else { return Vec::new() };
        let stops: Vec<&Access> = self.access[scope].iter().filter(|a| a.rect.w > 0.0 && a.rect.h > 0.0 && TAB_STOPS.contains(&a.role)).collect();
        reading_order(&stops.iter().map(|a| a.rect).collect::<Vec<_>>()).into_iter().map(|i| stops[i]).collect()
    }

    pub fn hold_ring(&mut self) {
        let has = |ui: &Ui, k: &str| ui.access.iter().any(|a| a.key == k);
        if has(self, "number-field") {
            if self.ring.as_ref().is_some_and(|k| !has(self, k)) {
                self.ring_held = self.ring.take();
            }
        } else if let Some(held) = self.ring_held.take().filter(|k| self.ring.is_none() && has(self, k)) {
            self.ring = Some(held);
        }
    }

    pub fn tab_from(&self, at: Option<&str>, back: bool) -> Option<&Access> {
        let stops = self.tab_stops();
        let n = stops.len();
        let i = at.and_then(|k| stops.iter().position(|a| a.key == k));
        let next = match (i, back) {
            (None, false) => 0,
            (None, true) => n.checked_sub(1)?,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        stops.get(next).copied()
    }

    pub fn image(&mut self, path: &std::path::Path, rect: Rect, radius: f32, clip: Option<Rect>) -> bool {
        let t = &mut self.thumbs;
        let found = t.slots.iter().position(|s| s.0 == path);
        let slot = match found {
            Some(i) => i,
            None if t.failed.contains(path) => return false,
            None => {
                let Some((pixels, size)) = thumbnail(path) else {
                    t.failed.insert(path.into());
                    return false;
                };
                let i = if t.slots.len() < THUMB_SLOTS {
                    t.slots.push((path.into(), size, self.time));
                    t.slots.len() - 1
                } else {
                    let oldest = (0..t.slots.len()).min_by(|&a, &b| t.slots[a].2.total_cmp(&t.slots[b].2)).unwrap_or(0);
                    t.slots[oldest] = (path.into(), size, self.time);
                    oldest
                };
                t.pending.push((i, pixels));
                i
            }
        };
        t.slots[slot].2 = self.time;
        let [sw, sh] = t.slots[slot].1;
        let aspect = rect.w / rect.h.max(1.0);
        let (uw, uh) = if sw / sh.max(1e-4) > aspect { (sh * aspect, sh) } else { (sw, sw / aspect) };
        let (u0, v0) = ((sw - uw) * 0.5, (sh - uh) * 0.5);
        let cell = 1.0 / THUMB_SLOTS as f32;
        let shown = clip.map_or(rect, |c| rect.intersect(&c));
        if shown.w < 1.0 || shown.h < 1.0 {
            return true;
        }
        let (fx, fy) = ([(shown.x - rect.x) / rect.w, (shown.x + shown.w - rect.x) / rect.w], [(shown.y - rect.y) / rect.h, (shown.y + shown.h - rect.y) / rect.h]);
        let uv = [(slot as f32 + u0 + uw * fx[0]) * cell, v0 + uh * fy[0], (slot as f32 + u0 + uw * fx[1]) * cell, v0 + uh * fy[1]];
        let rect = shown;
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color: [1.0; 4], border: uv, params: [radius, 0.0, 0.0, self.alpha], extra: [3.0, 0.0, 0.0, 0.0] });
        true
    }

    pub fn native(&mut self, key: &str, rect: Rect) {
        self.natives.push((key.into(), rect, self.quads.len(), self.alpha));
    }

    #[cfg(any(windows, test))]
    pub fn covered(&self, rect: Rect, since: usize) -> bool {
        self.quads.iter().skip(since).any(|q| Rect::new(q.rect[0], q.rect[1], q.rect[2], q.rect[3]).overlaps(&rect))
    }

    pub fn outline(&mut self, rect: Rect, radius: f32, color: [f32; 4]) {
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color: [0.0; 4], border: color, params: [radius, self.px(1.0), 0.0, self.alpha], extra: [0.0; 4] });
    }

    pub fn ring(&mut self, rect: Rect, radius: f32) {
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color: [0.0; 4], border: RING, params: [radius, self.px(1.5), 0.0, self.alpha], extra: [0.0; 4] });
    }

    /// The keyboard focus mark: a thin orange ring just outside `rect`, its corners following the control's own.
    pub fn focus(&mut self, rect: Rect, radius: f32) {
        let (gap, color) = (self.px(2.0), if self.contrast { [1.0; 4] } else { FOCUS });
        let r = Rect::new(rect.x - gap, rect.y - gap, rect.w + gap * 2.0, rect.h + gap * 2.0);
        self.quads.push(Quad { rect: [r.x, r.y, r.w, r.h], color: [0.0; 4], border: color, params: [radius.min(rect.h * 0.5) + gap, self.px(1.5), 0.0, self.alpha], extra: [0.0; 4] });
    }

    pub fn corner(&self, rect: Rect) -> f32 {
        self.corners.iter().rev().find(|c| c.0 == rect).map_or(self.px(ROUND), |c| c.1)
    }

    /// The field of a colour picker: saturation across and value down for `hue`, or every hue across with none.
    pub fn spectrum(&mut self, rect: Rect, radius: f32, hue: Option<f32>) {
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color: [0.0; 4], border: [0.0; 4], params: [radius, 0.0, 0.0, self.alpha], extra: [6.0, hue.unwrap_or(-1.0), 0.0, 0.0] });
    }

    /// The handle on a `spectrum`: white inside a dark edge, so it shows on any colour.
    pub fn knob(&mut self, centre: Vec2) {
        for (r, width, border) in [(self.px(7.0), self.px(3.0), KNOB_EDGE), (self.px(6.0), self.px(1.5), KNOB)] {
            self.quads.push(Quad { rect: [centre.x - r, centre.y - r, r * 2.0, r * 2.0], color: [0.0; 4], border, params: [r, width, 0.0, self.alpha], extra: [0.0; 4] });
        }
    }

    /// A light running round the border of `rect`, the mark of an open chat whose agent is working.
    pub fn beam(&mut self, rect: Rect, radius: f32, strength: f32, model: [f32; 4], ultra: bool) {
        let (glow, tail, lights) = if ultra { (ULTRA_GLOW, ULTRA_TAIL, 2) } else { (model.map(|c| c + (1.0 - c) * 0.35), veil(model, 0.0), 1) };
        let head = veil(glow, strength);
        for k in 0..lights {
            let phase = if self.reduced { -1.0 } else { (self.time / BEAM_SECONDS + k as f32 / lights as f32).fract() };
            self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color: tail, border: head, params: [radius, self.px(1.5), 0.0, 1.0], extra: [1.0, phase, 0.0, 0.0] });
        }
    }

    pub fn end(&mut self) {
        let start = std::time::Instant::now();
        let mut freed = 0;
        self.cache.retain(|_, c| {
            let keep = std::mem::take(&mut c.used) || freed >= FREED && start.elapsed() >= FREE_BUDGET;
            freed += !keep as usize;
            keep
        });
        if !self.settling.is_empty() {
            let mut access = std::mem::take(&mut self.access);
            for a in &mut access {
                a.label = self.settled(&a.label).unwrap_or_else(|| std::mem::take(&mut a.label));
                a.value = a.value.take().map(|v| self.settled(&v).unwrap_or(v));
            }
            self.access = access;
        }
        if privacy::on() {
            for a in &mut self.access {
                let hidden = a.value.as_deref().map(|v| if a.role == accesskit::Role::MultilineTextInput { privacy::read(v) } else { privacy::shown(v) });
                if let Some(std::borrow::Cow::Owned(hidden)) = hidden {
                    a.value = Some(hidden);
                }
            }
        }
        self.docs.retain(|_, d| std::mem::take(&mut d.1));
        self.heights.retain(|_, h| std::mem::take(&mut h.used));
        if self.last.len() > (self.cache.len() + self.heights.len()) * 2 {
            self.last.retain(|_, k| self.cache.contains_key(k) || self.heights.contains_key(k));
        }
        self.tweens.retain(|_, t| std::mem::take(&mut t.1));
        self.folds.retain(|_, t| std::mem::take(&mut t.1));
        self.swaps.retain(|_, s| std::mem::take(&mut s.used));
        self.counts.retain(|_, c| std::mem::take(&mut c.used));
        self.media.trim(self.time);
        let i = &mut self.input;
        (i.pressed, i.secondary, i.double, i.moved, i.scroll, i.pan) = (false, false, false, false, 0.0, 0.0);
        i.keys.clear();
    }

    pub fn motion_dt(&self) -> f32 {
        if self.reduced { 1.0 } else { self.dt }
    }

    fn faded(&self, c: [u8; 4]) -> [u8; 4] {
        let a = if self.contrast { 255.0 } else { c[3] as f32 };
        let c = if self.contrast && [DIM, FAINT].iter().any(|t| t[..3] == c[..3]) { TEXT } else { c };
        [c[0], c[1], c[2], (a * self.alpha) as u8]
    }

    fn push_text(&mut self, src: Src, pos: Vec2, clip: Rect, color: [u8; 4]) {
        if self.cover.is_empty() {
            return self.texts.push(TextItem { src, pos, clip, color, sweep: 0.0 });
        }
        let mut parts = vec![clip];
        for c in self.cover.iter().filter(|c| c.overlaps(&clip)) {
            parts = parts.iter().flat_map(|r| r.minus(c)).collect();
        }
        self.texts.extend(parts.into_iter().map(|clip| TextItem { src, pos, clip, color, sweep: 0.0 }));
    }

    fn solid(&self, c: [f32; 4]) -> [f32; 4] {
        if self.contrast { SCRIM } else { c }
    }

    pub fn px(&self, logical: f32) -> f32 {
        (logical * self.scale).round()
    }

    pub fn over_ui(&self, p: Vec2) -> bool {
        self.hits.iter().any(|r| r.contains(p))
    }

    pub fn hovered(&self, rect: Rect) -> bool {
        self.input.cursor.is_some_and(|p| rect.contains(p))
    }

    pub fn reach(&self, rect: Rect) -> Rect {
        let h = rect.h.max(self.px(ROW_LIST));
        Rect { y: rect.y - ((h - rect.h) * 0.5).round(), h, ..rect }
    }

    pub fn clicked(&self, rect: Rect) -> bool {
        self.input.pressed && self.hovered(rect) && !self.input.cursor.is_some_and(|p| self.held.iter().any(|m| m.contains(p)))
    }

    pub fn key(&mut self, named: NamedKey) -> bool {
        let found = self.input.keys.iter().position(|k| *k == Key::Named(named));
        found.map(|i| self.input.keys.remove(i)).is_some()
    }

    pub fn copy_key(&mut self) -> bool {
        let found = self.input.keys.iter().position(|k| matches!(k, Key::Shortcut(c) if c == "Ctrl+C" || c == "Ctrl+Shift+C"));
        found.map(|i| self.input.keys.remove(i)).is_some()
    }

    pub fn copy(text: String) {
        #[cfg(test)]
        quote::COPIED.with(|c| *c.borrow_mut() = text.clone());
        if let Some(mut clip) = input::clipboard() {
            let _ = clip.set_text(text);
        }
    }

    /// Drag selection over a monospace grid whose cell (0, 0) sits at `origin`: the ordered (row, col) range while one is
    /// selected, and the cell of a press released without dragging.
    pub fn grid_select(&mut self, key: &str, view: Rect, origin: Vec2, cell: Vec2) -> (Option<((usize, usize), (usize, usize))>, Option<(usize, usize)>) {
        let at = |p: Vec2| (((p.y - origin.y) / cell.y).floor().max(0.0) as usize, ((p.x - origin.x) / cell.x).round().max(0.0) as usize);
        let mut tapped = None;
        if let Some(p) = self.input.cursor {
            if self.input.pressed && view.contains(p) {
                self.grid = Some(Grid { key: key.into(), anchor: at(p), head: at(p), dragging: true });
            } else if let Some(g) = self.grid.as_mut().filter(|g| g.dragging && g.key == key) {
                if self.input.down {
                    g.head = at(p);
                } else {
                    g.dragging = false;
                    tapped = (g.anchor == g.head).then_some(g.anchor);
                }
            }
        }
        (self.grid_range(key), tapped)
    }

    pub fn grid_range(&self, key: &str) -> Option<((usize, usize), (usize, usize))> {
        self.grid.as_ref().filter(|g| g.key == key && g.anchor != g.head).map(|g| (g.anchor.min(g.head), g.anchor.max(g.head)))
    }

    pub fn new_input(&mut self) -> usize {
        self.inputs.push(TextInput::new(&mut self.fonts));
        self.inputs.len() - 1
    }

    pub fn set_input(&mut self, input: usize, text: &str) {
        self.set_input_in(input, text, Font::Text);
    }

    pub fn set_input_in(&mut self, input: usize, text: &str, font: Font) {
        self.inputs[input].set_text(&mut self.fonts, text, font);
        self.typed_at = self.time;
    }

    // shortcut: a 64-bit hash stands in for the text, key by the text itself if two labels ever collide
    fn cached(&mut self, text: &str, size: f32, font: Font, wrap: f32) -> (TextKey, Vec2) {
        self.cached_as(&privacy::shown(text), size, font, wrap)
    }

    fn cached_read(&mut self, text: &str, size: f32, font: Font, wrap: f32) -> (TextKey, Vec2) {
        self.cached_as(&privacy::read(text), size, font, wrap)
    }

    fn cached_as(&mut self, text: &str, size: f32, font: Font, wrap: f32) -> (TextKey, Vec2) {
        let line = (size * LINE).round();
        self.shaped(hash_of((text, (size * 16.0) as u32, font)), wrap, line, |fonts| {
            let mut buffer = Buffer::new(fonts, Metrics::new(size, line));
            buffer.set_rich_text(runs(text, font), &attrs(font), Shaping::Advanced, None);
            buffer
        })
    }

    fn shaped(&mut self, text: TextKey, wrap: f32, line: f32, make: impl FnOnce(&mut FontSystem) -> Buffer) -> (TextKey, Vec2) {
        let key = hash_of((text, wrap as u32));
        if let Some(c) = self.cache.get_mut(&key) {
            c.used = true;
            return (key, c.size);
        }
        let old = if wrap > 0.0 { self.last.insert(text, key) } else { None };
        let old = old.filter(|k| self.cache.get(k).is_some_and(|c| !c.used)).and_then(|k| self.cache.remove(&k));
        let mut buffer = old.map_or_else(|| make(&mut self.fonts), |c| c.buffer);
        buffer.set_size((wrap > 0.0).then_some(wrap), None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        let size = extent(&buffer, line);
        self.cache.insert(key, Cached { size, buffer, used: true });
        (key, size)
    }

    fn remembered(&mut self, memo: TextKey, near: bool) -> Option<f32> {
        let t = self.heights.get_mut(&memo)?;
        t.used = true;
        if near {
            t.near = self.clock;
        }
        if self.clock - t.near > KEPT {
            return Some(t.h);
        }
        t.keys.iter().for_each(|k| _ = self.cache.get_mut(k).map(|c| c.used = true));
        t.doc.and_then(|d| self.docs.get_mut(&d)).into_iter().for_each(|d| d.1 = true);
        Some(t.h)
    }

    pub fn tall(&mut self, text: &str, size: f32, wrap: f32, rich: bool, near: bool) -> f32 {
        let text_key = hash_of((text, rich, &self.folder, size.to_bits(), self.scale.to_bits()));
        let marks = if rich { self.run_marks() } else { Vec::new() };
        let memo = hash_of((text_key, wrap.to_bits(), self.lit(), marks, privacy::stamp()));
        if self.heights.get(&memo).is_some_and(|t| t.pictured.is_none_or(|at| at == self.media.changed)) {
            return self.remembered(memo, near).unwrap_or_default();
        }
        if !near && self.laid >= self.lay_budget {
            self.unsettled = true;
            let old = self.last.get(&text_key).copied().and_then(|k| self.remembered(k, near));
            return old.unwrap_or_else(|| text.lines().map(|l| (l.len() as f32 * size * 0.5 / wrap.max(size)).ceil().max(1.0)).sum::<f32>() * (size * LINE).round());
        }
        let start = std::time::Instant::now();
        let looks = self.media.looks;
        let (h, keys, doc) = if rich {
            self.lay(text, Vec2::ZERO, size, TEXT, wrap, None)
        } else {
            let (key, extent) = self.cached_read(text, size, Font::Text, wrap);
            (extent.y, vec![key], None)
        };
        self.laid = self.laid.saturating_add(start.elapsed());
        self.heights.insert(memo, Tall { h, keys, doc, used: true, near: self.clock, pictured: (self.media.looks != looks).then_some(self.media.changed) });
        self.last.insert(text_key, memo);
        h
    }

    pub fn measure(&mut self, text: &str, size: f32, font: Font) -> f32 {
        self.cached(text, size, font, 0.0).1.x
    }

    pub fn wrapped_height(&mut self, text: &str, size: f32, width: f32) -> f32 {
        self.cached(text, size, Font::Text, width).1.y
    }

    pub fn text(&mut self, text: &str, pos: Vec2, size: f32, color: [u8; 4], font: Font, clip: Option<Rect>) -> f32 {
        self.wrapped(text, pos, size, color, font, 0.0, clip).x
    }

    pub fn wrapped(&mut self, text: &str, pos: Vec2, size: f32, color: [u8; 4], font: Font, wrap: f32, clip: Option<Rect>) -> Vec2 {
        let (key, extent) = self.cached(text, size, font, wrap);
        let clip = clip.unwrap_or(Rect::new(0.0, 0.0, self.size.x, self.size.y));
        let color = self.faded(color);
        self.push_text(Src::Label(key), pos, clip, color);
        extent
    }

    pub fn text_as(&mut self, text: &str, pos: Vec2, size: f32, color: [u8; 4], font: Font, clip: Option<Rect>) {
        let key = self.cached_as(text, size, font, 0.0).0;
        let clip = clip.unwrap_or(Rect::new(0.0, 0.0, self.size.x, self.size.y));
        let color = self.faded(color);
        self.push_text(Src::Label(key), pos, clip, color);
    }

    /// A label whose text can be selected by dragging and copied with Ctrl+C.
    pub fn selectable(&mut self, text: &str, pos: Vec2, size: f32, color: [u8; 4], font: Font, wrap: f32, clip: Option<Rect>) -> Vec2 {
        let (key, extent) = self.cached(text, size, font, wrap);
        let clip = clip.unwrap_or(Rect::new(0.0, 0.0, self.size.x, self.size.y));
        self.select(key, extent, pos, color, clip, Some(&privacy::unmasked(text)));
        extent
    }

    pub fn prose(&mut self, text: &str, pos: Vec2, size: f32, color: [u8; 4], font: Font, wrap: f32, clip: Option<Rect>) -> Vec2 {
        let (key, extent) = self.cached_read(text, size, font, wrap);
        let clip = clip.unwrap_or(Rect::new(0.0, 0.0, self.size.x, self.size.y));
        self.select(key, extent, pos, color, clip, Some(text));
        extent
    }

    fn select(&mut self, key: TextKey, extent: Vec2, pos: Vec2, color: [u8; 4], clip: Rect, real: Option<&str>) {
        let area = Rect::new(pos.x, pos.y, extent.x.max(1.0), extent.y).intersect(&clip);
        let at = ((pos.x - self.origin.x).round() as i32, (pos.y - self.origin.y).round() as i32);
        let (spot, reach) = (self.spot, self.px(S8));
        let buffer = &self.cache[&key].buffer;
        if !self.find.is_empty() {
            let runs: Vec<_> = buffer.layout_runs().collect();
            for (i, line) in buffer.lines.iter().enumerate() {
                for (s, e) in find_spans(line_of(real, i, line.text()), &self.find) {
                    let now = self.find_now == Some(self.find_seen);
                    self.find_seen += 1;
                    let tone = if now { FOUND_NOW } else { FOUND };
                    for run in runs.iter().filter(|r| r.line_i == i) {
                        for (x, w) in run.highlight(Cursor::new(i, s), Cursor::new(i, e)) {
                            let full = Rect::new(pos.x + x, pos.y + run.line_top, w, run.line_height);
                            if now {
                                self.find_at.get_or_insert(full.y);
                            }
                            let r = full.intersect(&clip);
                            if r.w > 0.0 && r.h > 0.0 {
                                self.quads.push(Quad { rect: [r.x, r.y, r.w, r.h], color: tone, border: [0.0; 4], params: [self.px(3.0), 0.0, 0.0, self.alpha], extra: [0.0; 4] });
                            }
                        }
                    }
                }
            }
        }
        if let Some(p) = self.input.cursor {
            let hit = buffer.hit(p.x - pos.x, p.y - pos.y);
            let word = |c: Cursor| buffer.lines.get(c.line).map_or((c, c), |l| {
                let (a, b) = word_at(l.text(), c.index);
                (Cursor::new(c.line, a), Cursor::new(c.line, b))
            });
            if self.input.pressed && area.contains(p) && !self.held.iter().any(|m| m.contains(p)) {
                let double = self.input.double;
                self.selection = hit.map(|c| {
                    let (anchor, head) = if double { word(c) } else { (c, c) };
                    Selection { span: spot.map(|s| (s, s)), slid: self.quoting.slid, placed: true, key, at, anchor, head, dragging: true, word: double.then_some((anchor, head)) }
                });
            } else if let Some(s) = self.selection.as_mut().filter(|s| s.dragging && s.takes(key, at, spot, p, pos, reach)) {
                s.dragging = self.input.down;
                if let Some(c) = hit.filter(|_| self.input.down) {
                    (s.placed, s.key) = (true, key);
                    let start = s.span.map(|a| a.0);
                    s.span = start.zip(spot);
                    match s.word {
                        Some((from, to)) => {
                            let (a, b) = word(c);
                            (s.anchor, s.head) = if (spot, c.line, c.index) < (start, from.line, from.index) { (to, a) } else { (from, b) };
                        }
                        None => s.head = c,
                    }
                }
            }
        }
        if let Some((a, b)) = self.selection.as_ref().and_then(|s| s.within(key, at, spot, buffer)) {
            let at = |c: Cursor| (c.line, c.index);
            for run in buffer.layout_runs() {
                for (x, w) in run.highlight(a, b) {
                    let r = Rect::new(pos.x + x, pos.y + run.line_top, w, run.line_height).intersect(&clip);
                    if r.w > 0.0 && r.h > 0.0 && run.line_i >= a.line && run.line_i <= b.line {
                        self.quads.push(Quad { rect: [r.x, r.y, r.w, r.h], color: MARKED, border: [0.0; 4], params: [0.0, 0.0, 0.0, 1.0], extra: [0.0; 4] });
                        self.quoting.marks.extend(spot.map(|_| r));
                    }
                }
            }
            if spot.is_some() {
            } else if let Some(i) = self.input.keys.iter().position(|k| *k == Key::Shortcut("Ctrl+C".into())) {
                self.input.keys.remove(i);
                let picked = selected_text(buffer, at(a), at(b), real);
                if let Some(mut clip) = input::clipboard() {
                    let _ = clip.set_text(picked);
                }
            }
        }
        let color = self.faded(color);
        self.push_text(Src::Label(key), pos, clip, color);
    }

    /// A themed tooltip for the control at `rect`, drawn by `hints` once the cursor has rested on it.
    pub fn hint(&mut self, rect: Rect, text: &str) {
        if self.hovered(rect) {
            (self.hint, self.hint_side) = (Some((rect, text.into())), false);
        }
    }

    pub fn hint_beside(&mut self, rect: Rect, text: &str) {
        self.hint(rect, text);
        self.hint_side |= self.hovered(rect);
    }

    pub fn hint_row(&mut self, rect: Rect, row: Rect, text: &str) {
        if self.hovered(rect) {
            (self.hint, self.hint_side) = (Some((row, text.into())), true);
        }
    }

    /// Draws the pending tooltip above everything drawn so far; call it last in a frame.
    pub fn hints(&mut self) {
        let pending = self.hint.take().map(|(at, text)| (at, self.settled(&text).map_or(text, Into::into)));
        if self.input.pressed || (self.input.down && !self.hint_down) {
            self.hint_quiet = pending.as_ref().map(|h| h.0);
        }
        self.hint_down = self.input.down;
        self.hint_quiet = self.hint_quiet.filter(|q| self.input.cursor.is_some_and(|c| q.contains(c)));
        let quiet = self.hint_quiet.filter(|q| pending.as_ref().is_some_and(|h| h.0 == *q));
        let in_menu = |r: &Rect| self.menus.is_empty() || self.menus.iter().any(|m| m.contains(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)));
        let Some((anchor, text)) = pending.filter(|h| !self.input.down && quiet.is_none() && in_menu(&h.0)) else {
            self.hint_from = None;
            self.hint_lit = if self.reduced || self.input.down { 0.0 } else { self.hint_lit - self.dt / HINT_FADE };
            if let Some((anchor, text, side)) = self.hint_last.take_if(|_| self.hint_lit <= 0.0).is_none().then(|| self.hint_last.clone()).flatten() {
                self.tip(anchor, &text, side, self.hint_lit);
                self.unsettled = true;
            }
            return;
        };
        let fresh = if self.time - self.hint_warm < HINT_WARM { self.time - HINT_DELAY - 1.0 } else { self.time };
        let from = self.hint_from.filter(|h| h.0 == anchor).map_or(fresh, |h| h.1);
        self.hint_from = Some((anchor, from));
        if self.time - from < HINT_DELAY {
            (self.hint_last, self.unsettled) = (None, true);
            return;
        }
        self.hint_lit = if self.reduced { 1.0 } else { ((self.time - from - HINT_DELAY) / HINT_FADE).min(1.0) };
        self.hint_warm = self.time;
        self.tip(anchor, &text, self.hint_side, self.hint_lit);
        self.hint_last = Some((anchor, text, self.hint_side));
    }

    fn tip(&mut self, anchor: Rect, text: &str, side: bool, shown: f32) {
        let (size, pad) = (self.px(12.0), Vec2::new(self.px(S8), self.px(S4)));
        let table = text.contains('\t');
        // a tooltip beside its row wraps to the wider side's room, so it does not fall back to covering the rows above
        let beside = (self.size.x - anchor.x - anchor.w).max(anchor.x) - self.px(12.0) - pad.x * 2.0;
        let most = match side {
            true if beside >= self.px(120.0) => self.px(380.0).min(beside),
            true => (anchor.w - self.px(16.0) - pad.x * 2.0).max(self.px(120.0)),
            false => self.px(380.0),
        };
        let wrap = if !table && self.measure(text, size, Font::Text) > most { most } else { 0.0 };
        let extent = if table { self.columns(text, None, size, None) } else { self.cached(text, size, Font::Text, wrap).1 };
        let (w, h) = (extent.x + pad.x * 2.0, extent.y + pad.y * 2.0);
        let rect = hint_rect(self.size, anchor, Vec2::new(w, h), side, self.px(8.0), pad.y);
        let free = |r: &Rect| r.y >= 0.0 && r.y + r.h <= self.size.y && !self.embeds.iter().any(|e| e.clip.overlaps(r));
        let gap = self.px(4.0);
        let rect = [rect.y, anchor.y - h - gap, anchor.y + anchor.h + gap].map(|y| Rect::new(rect.x, y, w, h)).into_iter().find(free).unwrap_or(rect);
        self.occlude(rect);
        self.shadow(rect, self.px(ROUND_TIP), shown);
        let border = if self.contrast { [1.0; 4] } else { POPUP_EDGE };
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color: self.solid(POPUP), border, params: [self.px(ROUND_TIP), self.px(1.0), 2.0, shown], extra: [0.0; 4] });
        let alpha = std::mem::replace(&mut self.alpha, shown);
        let at = Vec2::new(rect.x + pad.x, rect.y + pad.y);
        if table {
            self.columns(text, Some(at), size, None);
        } else {
            self.wrapped(text, at, size, TEXT, Font::Text, wrap, None);
        }
        self.alpha = alpha;
    }

    pub fn columns(&mut self, text: &str, at: Option<Vec2>, size: f32, clip: Option<Rect>) -> Vec2 {
        let (gap, line, lead) = (self.px(S16), (size * LINE).round(), self.px(S4));
        let rows: Vec<Vec<(&str, &str, f32)>> = text
            .lines()
            .map(|l| {
                let cells = l.split('\t').map(|cell| {
                    let icon = cell.chars().next().filter(|c| ('\u{E000}'..='\u{F8FF}').contains(c)).map_or(0, char::len_utf8);
                    let (icon, rest) = cell.split_at(icon);
                    let mark = if icon.is_empty() { 0.0 } else { self.measure(icon, size, Font::Icon) + lead };
                    (icon, rest, mark + self.measure(rest, size, Font::Text))
                });
                cells.collect()
            })
            .collect();
        let mut widths: Vec<f32> = Vec::new();
        for row in &rows {
            for (i, cell) in row[..row.len() - 1].iter().enumerate() {
                widths.resize(widths.len().max(i + 1), 0.0);
                widths[i] = widths[i].max(cell.2);
            }
        }
        let mut extent = Vec2::new(0.0, rows.len() as f32 * line);
        for (j, row) in rows.iter().enumerate() {
            let mut x = 0.0;
            for (i, &(icon, rest, w)) in row.iter().enumerate() {
                if let Some(at) = at {
                    let pos = Vec2::new(at.x + x, at.y + j as f32 * line);
                    let mark = if icon.is_empty() { 0.0 } else { self.text(icon, pos + Vec2::new(0.0, self.px(2.0)), size, DIM, Font::Icon, clip) + lead };
                    self.text(rest, pos + Vec2::new(mark, 0.0), size, TEXT, Font::Text, clip);
                }
                extent.x = extent.x.max(x + w);
                x += widths.get(i).copied().unwrap_or(w) + gap;
            }
        }
        extent
    }

    /// Cuts the text drawn so far around `rect`, for something drawn over it: text renders above every quad.
    pub fn occlude(&mut self, rect: Rect) {
        let texts = std::mem::take(&mut self.texts);
        self.texts = texts.into_iter().flat_map(|t| t.clip.minus(&rect).into_iter().map(move |clip| TextItem { clip, ..t })).collect();
    }

    /// A ring round `centre` in `track`, filled with `fill` clockwise from the top over `share` of it.
    pub fn arc(&mut self, centre: Vec2, radius: f32, thick: f32, share: f32, fill: [u8; 4], track: [f32; 4], clip: Option<Rect>) {
        let [top, bottom] = clip.map_or([0.0; 2], |c| [c.y, c.y + c.h]);
        let fill = fill.map(|c| c as f32 / 255.0);
        let rect = [centre.x - radius, centre.y - radius, radius * 2.0, radius * 2.0];
        self.quads.push(Quad { rect, color: fill, border: track, params: [radius, thick, top, self.alpha], extra: [4.0, share.clamp(0.0, 1.0), bottom, 0.0] });
    }

    pub fn slice(&mut self, centre: Vec2, radius: f32, thick: f32, [from, to]: [f32; 2], color: [f32; 4], clip: Option<Rect>) {
        let rect = [centre.x - radius, centre.y - radius, radius * 2.0, radius * 2.0];
        let border = clip.map_or([0.0; 4], |c| [c.y, c.y + c.h, 0.0, 0.0]);
        self.quads.push(Quad { rect, color, border, params: [radius, thick, 0.0, self.alpha], extra: [4.0, to.min(1.0), from, 1.0] });
    }

    /// A dashed outline, the mark of a place that takes a dropped file.
    pub fn dashed(&mut self, rect: Rect) {
        let dashes = ((rect.w + rect.h) * 2.0 / self.px(12.0)).round().max(4.0);
        let params = [self.px(ROUND), self.px(1.5).max(1.0), 0.0, self.alpha];
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color: veil(DROP, 0.07), border: DROP, params, extra: [5.0, dashes, 0.0, 0.0] });
    }

    /// Top of a list of `content` height inside `view`: wheel input eased, newest rows kept at the bottom.
    pub fn scroll(&mut self, s: &mut Scroll, view: Rect, content: f32) -> f32 {
        let wheel = if self.hovered(view) { std::mem::take(&mut self.input.scroll) } else { 0.0 };
        let over = (content - view.h).max(0.0);
        s.content = content;
        s.target = wheeled(s.pos, s.target, wheel * self.px(60.0)).clamp(0.0, over);
        ease(&mut s.pos, s.target, SCROLL_RATE, self.dt);
        let top = if over == 0.0 { view.y } else { view.y + view.h - content + s.pos.min(over) };
        self.origin = Vec2::new(view.x, top);
        top
    }

    pub fn scroll_top(&mut self, s: &mut Scroll, view: Rect, content: f32) -> f32 {
        let wheel = if self.hovered(view) { std::mem::take(&mut self.input.scroll) } else { 0.0 };
        s.content = content;
        s.target = wheeled(s.pos, s.target, -wheel * self.px(60.0)).clamp(0.0, (content - view.h).max(0.0));
        ease(&mut s.pos, s.target, SCROLL_RATE, self.dt);
        self.origin = Vec2::new(view.x, view.y - s.pos.round());
        self.origin.y
    }

    pub fn bleed(&self, body: Rect) -> Rect {
        Rect { x: body.x - self.px(S8), w: body.w + self.px(S16), ..body }
    }

    pub fn well(&mut self, body: Rect) -> Rect {
        let (list, inset) = (self.bleed(body), self.px(S8));
        self.fill(self.bleed(list), self.px(ROUND_CARD) - inset, BUBBLE);
        Rect { y: list.y + inset, h: (list.h - inset * 2.0).max(0.0), ..list }
    }

    pub fn scroll_cue(&mut self, pos: f32, content: f32, view: Rect) {
        let over = content - view.h;
        if over < 1.0 || view.h < 1.0 {
            return;
        }
        self.soften(view, pos, over - pos);
        let h = (view.h * view.h / content).max(self.px(24.0)).min(view.h);
        let y = view.y + (view.h - h) * (pos / over).clamp(0.0, 1.0);
        self.fill(Rect::new(view.x + view.w + self.px(2.0), y, self.px(3.0), h), self.px(1.5), SCROLL_CUE);
    }

    pub fn soften(&mut self, view: Rect, above: f32, below: f32) {
        let band = self.px(S16).min(view.h * 0.5);
        let [above, below] = [above, below].map(|left| (left / band.max(1.0)).clamp(0.0, 1.0));
        if self.contrast || above + below <= 0.0 {
            return;
        }
        let step = band / FADE_STEPS as f32;
        let mut slices = vec![(Rect { y: view.y + band, h: view.h - band * 2.0, ..view }, 1.0)];
        for k in 0..FADE_STEPS {
            let gone = 1.0 - (k as f32 + 0.5) / FADE_STEPS as f32;
            let from = (k as f32 * step).round();
            let h = ((k + 1) as f32 * step).round() - from;
            slices.push((Rect { y: view.y + from, h, ..view }, 1.0 - above * gone));
            slices.push((Rect { y: view.y + view.h - from - h, h, ..view }, 1.0 - below * gone));
        }
        let texts = std::mem::take(&mut self.texts);
        self.texts.reserve(texts.len() + slices.len() * 2);
        for t in texts {
            let tall = match t.src {
                Src::Label(key) => self.cache.get(&key).map_or(0.0, |c| c.size.y),
                Src::Input(_) => 0.0,
            };
            let ink = Rect { y: t.pos.y, h: tall, ..t.clip }.intersect(&t.clip);
            let near = ink.h > 0.0 && ink.overlaps(&view) && (ink.y < view.y + band || ink.y + ink.h > view.y + view.h - band);
            if !near {
                self.texts.push(t);
                continue;
            }
            self.texts.extend(ink.minus(&view).into_iter().map(|clip| TextItem { clip, ..t }));
            for (slice, k) in &slices {
                let clip = ink.intersect(slice);
                if clip.w > 0.0 && clip.h > 0.0 {
                    let [r, g, b, a] = t.color;
                    self.texts.push(TextItem { clip, color: [r, g, b, (a as f32 * k) as u8], ..t });
                }
            }
        }
    }

    pub fn fit(&mut self, text: &str, size: f32, font: Font, room: f32) -> String {
        if self.measure(text, size, font) <= room {
            return text.into();
        }
        let text = privacy::shown(text);
        let chars: Vec<char> = text.chars().collect();
        let cut = |n: usize| chars[..n].iter().collect::<String>().trim_end().to_string() + "…";
        let (mut lo, mut hi) = (0, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if self.cached_as(&cut(mid), size, font, 0.0).1.x <= room {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        cut(lo)
    }

    pub fn text_in(&mut self, text: &str, row: Rect, size: f32, color: [u8; 4], font: Font, clip: Option<Rect>) -> f32 {
        let y = row.y + (row.h - (size * LINE).round()) * 0.5;
        self.text(text, Vec2::new(row.x, y), size, color, font, clip)
    }

    pub fn fill(&mut self, rect: Rect, radius: f32, color: [f32; 4]) {
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color, border: [0.0; 4], params: [radius, 0.0, 0.0, self.alpha], extra: [0.0; 4] });
    }

    pub fn ground(&mut self, opacity: f32) {
        let all = Rect::new(0.0, 0.0, self.size.x, self.size.y);
        self.fill(all, 0.0, [GROUND[0], GROUND[1], GROUND[2], opacity]);
        if opacity >= 0.5 {
            let strip = self.px(CAPTION);
            self.hits.push(Rect::new(0.0, strip, all.w, all.h - strip));
        }
    }

    pub fn panel(&mut self, rect: Rect, radius: f32, opacity: f32) {
        let params = [radius, self.px(1.0), if self.contrast { 1.0 } else { CARD_GLASS }, opacity];
        let border = if self.contrast { [1.0; 4] } else { self.under(rect) };
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color: self.solid(GLASS), border, params, extra: [0.0; 4] });
        self.hits.push(rect);
    }

    fn under(&self, rect: Rect) -> [f32; 4] {
        let cards = self.quads.iter().filter(|q| q.params[2] == CARD_GLASS && q.extra[0] == 0.0);
        let shared = cards.map(|q| Rect::new(q.rect[0], q.rect[1], q.rect[2], q.rect[3]).intersect(&rect));
        let r = shared.max_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h))).unwrap_or_default();
        [r.x, r.y, r.x + r.w, r.y + r.h]
    }

    pub fn lens(&mut self, rect: Rect, radius: f32, opacity: f32) {
        self.panel(rect, radius, opacity);
        if let (false, Some(q)) = (self.contrast, self.quads.last_mut()) {
            q.params[2] = 3.0;
        }
    }

    pub fn popup(&mut self, rect: Rect, radius: f32, opacity: f32) {
        self.shadow(rect, radius, opacity);
        let border = if self.contrast { [1.0; 4] } else { POPUP_EDGE };
        self.quads.push(Quad { rect: [rect.x, rect.y, rect.w, rect.h], color: self.solid(POPUP), border, params: [radius, self.px(1.0), 2.0, opacity], extra: [0.0; 4] });
        self.hits.push(rect);
    }

    pub fn button(&mut self, rect: Rect) -> bool {
        self.round_button(rect, self.px(ROUND))
    }

    pub fn round_button(&mut self, rect: Rect, radius: f32) -> bool {
        self.corners.push((rect, radius));
        let hovered = self.hovered(rect);
        let t = self.transition(&format!("button:{:.0}:{:.0}", rect.x, rect.y), hovered, anim::FAST);
        if t > 0.0 {
            let pressed = hovered && self.input.down;
            let inset = if pressed { self.px(1.0) } else { 0.0 };
            let r = Rect::new(rect.x + inset, rect.y + inset, rect.w - inset * 2.0, rect.h - inset * 2.0);
            self.fill(r, radius - inset, veil(HOVER, HOVER[3] * t * if pressed { 2.0 } else { 1.0 }));
        }
        self.clicked(rect)
    }

    fn bottom(&self) -> f32 {
        if self.floor > 0.0 { self.floor } else { self.size.y }
    }

    fn menu_rows(&self, anchor: Rect) -> (usize, usize) {
        let (row, gap, pad) = (self.px(ROW_LIST), self.px(S8), self.px(S8));
        let rows = |room: f32| ((room - gap - pad * 3.0) / row).max(0.0) as usize;
        (rows(anchor.y - self.px(CAPTION)), rows(self.bottom() - anchor.y - anchor.h))
    }

    /// A closing menu shrinks back to its anchor and takes no input; drop it once `Menu::done`.
    fn count_badge_width(&mut self, n: usize) -> f32 {
        let count = if n > 9 { "9+".to_string() } else { n.to_string() };
        (self.measure(&count, self.px(9.5), Font::Label) + self.px(7.0)).max(self.px(13.0))
    }

    /// The small pale pill with a count in it, its top left at `at`; shows 9+ past nine.
    pub fn count_badge(&mut self, n: usize, at: Vec2) {
        let (count, small, high) = (if n > 9 { "9+".to_string() } else { n.to_string() }, self.px(9.5), self.px(13.0));
        let digits = self.measure(&count, small, Font::Label);
        let badge = Rect::new(at.x, at.y, self.count_badge_width(n), high);
        self.fill(badge, high * 0.5, BADGE);
        self.text_in(&count, Rect { x: (badge.x + (badge.w - digits) * 0.5).round(), ..badge }, small, BADGE_TEXT, Font::Label, None);
    }

    pub fn menu(&mut self, m: &mut Menu, anchor: Rect, above: bool, width: f32, items: &[String]) -> Option<usize> {
        let (row, pad, size) = (self.px(ROW_LIST), self.px(S8), self.px(13.0));
        let heights: Vec<f32> = items.iter().map(|i| if *i == RULE { self.px(S16) } else { row }).collect();
        let tops: Vec<f32> = heights.iter().scan(0.0, |y, h| Some(std::mem::replace(y, *y + h))).collect();
        let content: f32 = heights.iter().sum();
        let rules = items.iter().filter(|i| **i == RULE).count();
        let real = (items.len() - rules).max(1);
        let (mut col, mut need): (f32, f32) = (0.0, 0.0);
        for item in items.iter().filter(|i| **i != RULE) {
            let (name, about) = item.split_once('\t').unwrap_or((item, ""));
            let (lead, name) = lead_icon(name);
            col = col.max(self.measure(name, size, code(name)) + lead.map_or(0.0, |_| self.px(24.0)));
            if !about.is_empty() && !m.tips {
                need = need.max(self.px(32.0) + self.measure(about, size, Font::Text));
            }
        }
        let pin_w = if m.pins.is_empty() { 0.0 } else { self.px(24.0) };
        need += pin_w;
        let width = width.max((col.min(self.px(320.0)) + need + self.px(S16) + pad * 2.0).min(self.px(560.0))).min(self.size.x - pad * 2.0);
        let col = col.min(width * 0.6);
        let (gap, want) = (self.px(8.0), real.min(if m.rows > 0 { m.rows } else { MENU_ROWS }));
        let (up, down) = self.menu_rows(anchor);
        let (near, far) = if above { (up, down) } else { (down, up) };
        let above = if near < want.min(MENU_FLOOR) && far > near { !above } else { above };
        let shown = want.min(if above { up } else { down }.max(MENU_FLOOR));
        let view = (shown as f32 * row + (rules * shown) as f32 / real as f32 * self.px(S16)).min(content);
        let full = view + pad * 2.0;
        let live = !m.closing;
        m.t = (m.t + self.motion_dt() / if live { anim::BASE } else { -anim::FAST }).clamp(0.0, 1.0);
        let h = (full * anim::bezier(anim::EASE, m.t)).round();
        let x = if m.right { anchor.x + anchor.w - width } else { anchor.x }.min(self.size.x - width - pad).max(pad);
        let top = if above { anchor.y - gap - full } else { anchor.y + anchor.h + gap };
        let top = top.min(self.bottom().max(anchor.y) - full - pad).max(self.px(CAPTION) + pad);
        let panel = Rect::new(x, if above { top + full - h } else { top }, width, h);
        let list = Rect::new(x, top + pad, width, full - pad * 2.0).intersect(&panel);
        m.rect = if h < 2.0 { Rect::default() } else { panel };
        if h < 2.0 {
            return None;
        }
        self.popup(panel, self.px(ROUND_CARD), m.t.min(1.0));
        self.occlude(Rect { y: panel.y - if above { 0.0 } else { gap }, h: panel.h + gap, ..panel });
        self.menus.push(panel);
        if live {
            self.open_menus.push(panel);
        }

        let last = items.len().saturating_sub(1);
        let len = items.len();
        let step = |from: usize, down: bool| (1..=len).map(|k| if down { (from + k) % len } else { (from + len - k) % len }).find(|&i| items[i] != RULE && !items[i].starts_with(HEAD)).unwrap_or(from);
        let before = m.sel.min(last);
        m.sel = if items.get(before).is_some_and(|i| i.starts_with(HEAD)) { step(before, true) } else { before };
        if live && self.key(NamedKey::ArrowDown) {
            m.sel = step(m.sel, true);
        }
        if live && self.key(NamedKey::ArrowUp) {
            m.sel = step(m.sel, false);
        }
        if !items.is_empty() && (m.sel != before || (live && m.t < 0.5)) {
            let head = if m.sel > 0 && items[m.sel - 1].starts_with(HEAD) { tops[m.sel - 1] } else { tops[m.sel] };
            m.target = m.target.clamp((tops[m.sel] + heights[m.sel] - view).max(0.0).min(head), head);
        }
        let wheel = if live && self.hovered(panel) { std::mem::take(&mut self.input.scroll) } else { 0.0 };
        m.target = wheeled(m.scroll, m.target, -wheel * row * 2.0).clamp(0.0, (content - view).max(0.0));
        ease(&mut m.scroll, m.target, 18.0, self.dt);
        if live {
            let ends = self.px(4.0);
            self.scroll_cue(m.scroll, content - ends * 2.0, Rect::new(x + pad, top + pad + ends, width - pad * 2.0, full - (pad + ends) * 2.0));
        }

        let mut picked = (live && !items.is_empty() && !m.locked.contains(&m.sel) && self.key(NamedKey::Enter)).then_some(m.sel);
        let typed = if live && !m.pins.is_empty() { self.input.keys.iter().position(|k| matches!(k, Key::Text(t) if t.eq_ignore_ascii_case("p"))) } else { None };
        m.pin = typed.map(|i| self.input.keys.remove(i)).map(|_| m.sel).filter(|&i| m.pins.get(i).is_some_and(Option::is_some));
        let first = self.access.len();
        let plain = |i: usize| items[i] != RULE && !items[i].starts_with(HEAD);
        let spot = |i: usize, scroll: f32| Rect::new(x + pad, top + pad + tops[i] - scroll, width - pad * 2.0, heights[i]);
        let aims = live && (self.input.moved || wheel != 0.0);
        let over = (0..len).find(|&i| aims && plain(i) && self.hovered(spot(i, m.scroll).intersect(&list)));
        m.sel = over.unwrap_or(m.sel);
        if m.sel < len && plain(m.sel) {
            let lit = m.glide(tops[m.sel], over.is_some(), self.motion_dt());
            let pill = Rect { y: top + pad + lit - m.scroll, ..spot(m.sel, 0.0) }.intersect(&list);
            if pill.h > 0.0 {
                self.fill(pill, self.px(ROUND_CARD) - pad, HOVER);
            }
        }
        let alpha = |c: [u8; 4]| [c[0], c[1], c[2], (c[3] as f32 * m.t.min(1.0)) as u8];
        for (i, item) in items.iter().enumerate() {
            let r = Rect::new(x + pad, top + pad + tops[i] - m.scroll, width - pad * 2.0, heights[i]);
            let visible = r.intersect(&list);
            if visible.h <= 0.0 {
                continue;
            }
            if *item == RULE {
                let line = Rect::new(r.x + self.px(S8), (r.y + r.h * 0.5).round(), r.w - self.px(S16), self.px(1.0).max(1.0));
                if line.intersect(&list).h > 0.0 {
                    self.fill(line, 0.0, veil(HAIR, HAIR[3] * m.t.min(1.0)));
                }
                continue;
            }
            if let Some(name) = item.strip_prefix(HEAD) {
                self.text_in(name, Rect { x: r.x + self.px(S8), y: r.y + self.px(S8), h: r.h - self.px(S8), ..r }, self.px(11.0), alpha(DIM), Font::Tag, Some(visible));
                if live {
                    self.describe(format!("heading:{name}"), accesskit::Role::Label, name, visible);
                }
                continue;
            }
            let pin = m.pins.get(i).copied().flatten().map(|on| (on, Rect { x: r.x + r.w - pin_w - self.px(4.0), w: pin_w, ..r }));
            let on_pin = pin.is_some_and(|p| self.hovered(p.1.intersect(&visible)));
            if live && self.hovered(visible) && self.input.pressed && !m.locked.contains(&i) {
                if on_pin {
                    m.pin = Some(i);
                } else {
                    picked = Some(i);
                }
            }
            let solid = self.alpha;
            if m.locked.contains(&i) {
                self.alpha *= 0.45;
            }
            let (name, about) = item.split_once('\t').unwrap_or((item, ""));
            let (lead, name) = lead_icon(name);
            let (mut name, mut icons) = (name, Vec::new());
            while let Some((at, _)) = name.char_indices().last().filter(|(_, c)| ('\u{E000}'..='\u{F8FF}').contains(c)) {
                icons.insert(0, &name[at..]);
                name = name[..at].trim_end();
            }
            let key = m.keys.get(i).map_or("", String::as_str);
            let kw = if key.is_empty() { 0.0 } else { self.measure(key, size, Font::Text) + self.px(12.0) };
            if live {
                let said = if about.is_empty() { name.to_string() } else { format!("{name}, {about}") };
                let said = if icons.contains(&"\u{E73E}") { format!("{said}, current") } else { said };
                let said = if key.is_empty() { said } else { format!("{said}, {key}") };
                self.describe(format!("menu:{i}:{name}"), accesskit::Role::MenuItem, said, visible);
            }
            if !key.is_empty() {
                self.text_in(key, Rect { x: r.x + r.w - self.px(S8) - kw + self.px(12.0), ..r }, size, alpha(if i == m.sel { DIM } else { FAINT }), Font::Text, Some(visible));
            }
            let mut label = Rect { x: r.x + self.px(S8), ..r };
            if let Some(lead) = lead {
                if lead == orb::ORB {
                    self.row_orb(label, Some(visible));
                } else {
                    self.text_in(lead, label, size, alpha(if i == m.sel { TEXT } else { DIM }), Font::Icon, Some(visible));
                }
                label.x += self.px(24.0);
            }
            let (col, about) = (col - (label.x - r.x - self.px(10.0)), if m.tips { "" } else { about });
            if live && m.tips {
                self.hint_beside(visible, item.split_once('\t').map_or("", |i| i.1));
            }
            let mark: f32 = icons.iter().map(|icon| self.measure(icon, size, Font::Icon) + self.px(8.0)).sum();
            let fitted = self.fit(name, size, code(name), if about.is_empty() { r.w - self.px(S16) - kw - pin_w } else { col } - mark);
            if live && fitted != name {
                self.hint(visible, name);
            }
            let mut end = label.x + self.text_in(&fitted, label, size, alpha(if i == m.sel { TEXT } else { DIM }), code(name), Some(visible));
            for icon in icons {
                end += self.px(8.0) + self.text_in(icon, Rect { x: end + self.px(8.0), ..r }, size, alpha(AMBER), Font::Icon, Some(visible));
            }
            if let Some((_, n)) = m.badge.filter(|b| b.0 == i) {
                let w = self.count_badge_width(n);
                let faded = self.alpha;
                self.alpha *= m.t.min(1.0);
                self.count_badge(n, Vec2::new(r.x + r.w - self.px(S8) - pin_w - w, (r.y + (r.h - self.px(13.0)) * 0.5).round()));
                self.alpha = faded;
            }
            if let Some((on, at)) = pin.filter(|p| p.0 || i == m.sel) {
                let tone = if on_pin || on { TEXT } else { DIM };
                let spot = Rect { x: at.x + self.px(5.0), ..at };
                if on {
                    self.text_in(icons::PINNED, spot, size, alpha(tone), Font::Icon, Some(visible));
                }
                self.text_in(icons::PIN, spot, size, alpha(tone), Font::Icon, Some(visible));
                if live {
                    let tip = if on { "Unpin from the bar (P)" } else { "Pin to the bar (P)" };
                    self.hint(at.intersect(&visible), tip);
                    self.describe(format!("pin:{i}:{name}"), accesskit::Role::Button, format!("{tip}: {name}"), at.intersect(&visible));
                }
            }
            if !about.is_empty() {
                let x = end.max(label.x + col) + self.px(12.0);
                let shown = self.fit(about, size, Font::Text, r.x + r.w - self.px(S8) - kw - x);
                self.text_in(&shown, Rect { x, ..r }, size, alpha(if i == m.sel { DIM } else { FAINT }), Font::Text, Some(visible));
                if live && shown != about {
                    self.hint(visible, about);
                }
            }
            self.alpha = solid;
        }
        if live {
            self.scope(first, true);
        }
        if let Some(i) = self.ring.as_deref().filter(|k| self.access[first..].iter().any(|a| a.key == *k)).and_then(|k| k.split(':').nth(1)?.parse().ok()) {
            m.sel = i;
        }
        picked
    }

    pub fn signature(&self) -> (Option<u64>, u64) {
        let words = self.words(|t| t.sweep == 0.0);
        if self.snap || self.wipe.is_some() || !self.media.uploads.is_empty() || !self.media.dropped.is_empty() || !self.thumbs.pending.is_empty() {
            return (None, words);
        }
        let mut h = hasher();
        let mut from = 0;
        for p in &self.pulses {
            h.write(bytemuck::cast_slice(&self.quads[from..p.at.start]));
            (p.at.len(), p.bits()).hash(&mut h);
            from = p.at.end;
        }
        h.write(bytemuck::cast_slice(&self.quads[from..]));
        (&self.textured, words, self.words(|t| t.sweep > 0.0)).hash(&mut h);
        (Some(h.finish()), words)
    }

    fn words(&self, pick: impl Fn(&&TextItem) -> bool) -> u64 {
        let mut h = hasher();
        [self.size.x, self.size.y, self.scale, self.flat, self.light].map(f32::to_bits).hash(&mut h);
        for t in self.texts.iter().filter(pick) {
            [t.pos.x, t.pos.y, t.clip.x, t.clip.y, t.clip.w, t.clip.h, t.sweep].map(f32::to_bits).hash(&mut h);
            t.color.hash(&mut h);
            match t.src {
                Src::Label(key) => key.hash(&mut h),
                Src::Input(i) => {
                    let b = self.inputs[i].buffer();
                    let (s, (w, tall)) = (b.scroll(), b.size());
                    (i, s.line, s.vertical.to_bits(), s.horizontal.to_bits(), w.map(f32::to_bits), tall.map(f32::to_bits)).hash(&mut h);
                    b.lines.iter().for_each(|l| l.text().hash(&mut h));
                }
            }
        }
        h.finish()
    }

    #[cfg(test)]
    pub fn drawn(&self) -> Vec<String> {
        let whole = |b: &Buffer| b.lines.iter().map(|l| l.text()).collect::<Vec<_>>().join("\n");
        self.texts.iter().filter_map(|t| match t.src {
            Src::Label(key) => self.cache.get(&key).map(|c| whole(&c.buffer)),
            Src::Input(i) => Some(whole(self.inputs[i].buffer())),
        }).collect()
    }

    pub fn text_areas(&mut self, swept: bool) -> (&mut FontSystem, &mut SwashCache, Vec<TextArea<'_>>) {
        let slices: Vec<TextItem> = self.texts.iter().filter(|t| swept && t.sweep > 0.0).flat_map(|t| self.sweep(t).map(|(clip, color)| TextItem { clip, color, ..*t })).collect();
        let Ui { fonts, swash, texts, cache, inputs, .. } = self;
        let areas = texts
            .iter()
            .filter(|t| !swept && t.sweep == 0.0)
            .chain(&slices)
            .filter_map(|t| {
                let buffer = match &t.src {
                    Src::Label(key) => &cache.get(key)?.buffer,
                    Src::Input(i) => inputs[*i].buffer(),
                };
                let c = t.clip;
                Some(TextArea {
                    buffer,
                    left: t.pos.x,
                    top: t.pos.y,
                    scale: 1.0,
                    bounds: TextBounds { left: c.x as i32, top: c.y as i32, right: (c.x + c.w) as i32, bottom: (c.y + c.h) as i32 },
                    default_color: Color::rgba(t.color[0], t.color[1], t.color[2], t.color[3]),
                    custom_glyphs: &[],
                })
            })
            .collect();
        (fonts, swash, areas)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_that_looks_the_same_has_the_same_signature() {
        let mut ui = Ui::new();
        let mut look = |text: &str, x: f32, light: f32| {
            ui.begin(Vec2::new(400.0, 300.0), 1.0, 0.016);
            ui.light = light;
            ui.fill(Rect::new(x, 10.0, 40.0, 20.0), 4.0, HOVER);
            ui.text(text, Vec2::new(20.0, 40.0), 13.0, TEXT, Font::Text, None);
            let look = ui.signature().0.unwrap();
            ui.end();
            look
        };
        let first = look("7s ago", 10.0, 0.0);
        assert_eq!(first, look("7s ago", 10.0, 0.0));
        assert!([look("8s ago", 10.0, 0.0), look("7s ago", 11.0, 0.0), look("7s ago", 10.0, 1.0)].iter().all(|l| *l != first));
        ui.wipe = Some((Vec2::ZERO, 1.0));
        assert_eq!(ui.signature().0, None, "a frame with more to it than quads and text is always drawn");
    }

    #[test]
    fn a_row_tip_sits_beside_its_row_and_clear_of_the_rows_around_it() {
        let screen = Vec2::new(1280.0, 800.0);
        let row = Rect::new(400.0, 300.0, 320.0, 32.0);
        let tip = hint_rect(screen, row, Vec2::new(200.0, 60.0), true, 8.0, 5.0);
        assert!(tip.x >= row.x + row.w, "to the right of the card's rows");
        let at_edge = Rect { x: 1280.0 - 320.0, ..row };
        let tip = hint_rect(screen, at_edge, Vec2::new(200.0, 60.0), true, 8.0, 5.0);
        assert!(tip.x + tip.w <= at_edge.x, "to the left when the right has no room");
        let wide = Rect { x: 20.0, w: 1240.0, ..row };
        let tip = hint_rect(screen, wide, Vec2::new(200.0, 30.0), true, 8.0, 5.0);
        assert!(tip.y >= wide.y && tip.y + tip.h <= wide.y + wide.h && tip.x + tip.w <= wide.x + wide.w, "over its own row when neither side has room");
        let tall = hint_rect(screen, wide, Vec2::new(600.0, 50.0), true, 8.0, 5.0);
        assert_eq!(tall.y, wide.y, "a tip taller than its row grows down from the row, never over the row above");
        let tip = hint_rect(screen, row, Vec2::new(200.0, 60.0), false, 8.0, 5.0);
        assert_eq!((tip.y + tip.h, tip.x), (row.y - 8.0, 460.0), "a plain tip stays above, centred");
        let top = hint_rect(screen, Rect { y: 10.0, ..row }, Vec2::new(200.0, 60.0), false, 8.0, 5.0);
        assert_eq!(top.y, 10.0 + 32.0 + 8.0, "and drops below at the top of the screen");
    }

    #[test]
    fn icon_font_falls_back_to_mdl2_without_fluent() {
        assert_eq!(icon_font(|_| true), "Segoe Fluent Icons");
        assert_eq!(icon_font(|n| n == "Segoe MDL2 Assets"), "Segoe MDL2 Assets");
        assert_eq!(icon_font(|_| false), "Nova Icons");
    }

    #[test]
    fn nova_icons_has_every_private_use_glyph_the_sources_use() {
        fn walk(dir: &std::path::Path, found: &mut std::collections::BTreeSet<u32>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, found);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for part in text.split("\\u{").skip(1) {
                        if let Some(code) = part.split('}').next().and_then(|h| u32::from_str_radix(h, 16).ok()) {
                            found.insert(code);
                        }
                    }
                }
            }
        }
        let mut found = std::collections::BTreeSet::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        let face = ttf_parser::Face::parse(FONTS[3], 0).unwrap();
        let missing: Vec<String> = found
            .into_iter()
            .filter(|c| (0xE000..=0xF8FF).contains(c) && !matches!(c, 0xE000 | 0xF8FF))
            .filter(|c| face.glyph_index(char::from_u32(*c).unwrap()).is_none())
            .map(|c| format!("{c:X}"))
            .collect();
        assert!(missing.is_empty(), "NovaIcons.ttf lacks {missing:?}");
    }

    #[test]
    fn icons_inside_text_are_shaped_in_the_icon_font() {
        let runs = runs("\u{E72C} Refresh 12", Font::Label);
        assert_eq!(runs.iter().map(|r| r.0).collect::<Vec<_>>(), ["\u{E72C}", " ", "Refresh", " ", "12"]);
        assert_eq!(runs[0].1.family, attrs(Font::Icon).family);
        assert_eq!(runs[2].1.family, attrs(Font::Label).family);
        assert_eq!(super::runs(FEATHER, Font::Icon)[0].1.family, Family::Name("Nova Icons"), "Windows has no feather icon");
    }

    #[test]
    fn chords_name_held_modifiers_in_order() {
        assert_eq!(chord(ModifiersState::CONTROL, "y"), "Ctrl+Y");
        assert_eq!(chord(ModifiersState::ALT, "m"), "Alt+M");
        assert_eq!(chord(ModifiersState::CONTROL | ModifiersState::SHIFT, "p"), "Ctrl+Shift+P");
    }

    #[test]
    fn tab_walks_the_scope_controls_in_reading_order_and_wraps() {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        ui.describe("behind", accesskit::Role::Button, "", Rect::new(0.0, 0.0, 40.0, 40.0));
        let first = ui.access.len();
        ui.describe("swatch", accesskit::Role::RadioButton, "", Rect::new(300.0, 106.0, 20.0, 20.0));
        ui.describe("row", accesskit::Role::Button, "", Rect::new(100.0, 100.0, 400.0, 32.0));
        ui.describe("title", accesskit::Role::Label, "", Rect::new(100.0, 60.0, 200.0, 32.0));
        ui.describe("close", accesskit::Role::Button, "", Rect::new(480.0, 64.0, 24.0, 24.0));
        ui.describe("next", accesskit::Role::Button, "", Rect::new(100.0, 140.0, 400.0, 32.0));
        ui.scope(first, false);
        let order: Vec<&str> = ui.tab_stops().iter().map(|a| a.key.as_str()).collect();
        assert_eq!(order, ["close", "row", "swatch", "next"], "labels and controls outside the card are skipped");
        let step = |at: Option<&str>, back| ui.tab_from(at, back).map(|a| a.key.clone());
        assert_eq!((step(None, false), step(None, true)), (Some("close".into()), Some("next".into())));
        assert_eq!((step(Some("next"), false), step(Some("close"), true)), (Some("close".into()), Some("next".into())), "both ends wrap");
    }

    #[test]
    fn find_spans_mark_every_match_ignoring_case() {
        assert_eq!(find_spans("Foo bar FOO", "foo"), [(0, 3), (8, 11)]);
        assert_eq!(find_spans("aaaa", "aa"), [(0, 2), (2, 4)]);
        assert_eq!(find_spans("Ünïcode ünï", "ünï"), [(0, 5), (10, 15)]);
        assert!(find_spans("abc", "").is_empty());
    }

    #[test]
    fn thumbnails_decode_common_image_formats() {
        let dir = std::env::temp_dir().join(format!("nova-thumb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for ext in ["png", "jpg", "gif", "webp", "bmp"] {
            let path = dir.join(format!("a.{ext}"));
            image::save_buffer(&path, &[200u8; 4 * 3 * 2], 4, 2, image::ExtendedColorType::Rgb8).unwrap();
            let (_, size) = thumbnail(&path).unwrap_or_else(|| panic!("{ext} did not decode"));
            assert_eq!(size[0], size[1] * 2.0, "{ext}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ease_reaches_target_without_overshoot() {
        let mut v = 0.0;
        for _ in 0..240 {
            ease(&mut v, 1.0, 20.0, 1.0 / 60.0);
            assert!(v <= 1.0);
        }
        assert!(v > 0.999);
    }

    #[test]
    fn menu_grows_open_and_shrinks_closed_without_taking_input() {
        let mut ui = Ui::new();
        let mut m = Menu::default();
        let items = ["one".to_string(), "two".to_string()];
        let anchor = Rect::new(100.0, 300.0, 80.0, 30.0);
        let frame = |ui: &mut Ui, m: &mut Menu, keys: Vec<Key>| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.input.keys = keys;
            let picked = ui.menu(m, anchor, true, 120.0, &items);
            (picked, ui.hits.last().map_or(0.0, |r| r.h))
        };
        let (_, first) = frame(&mut ui, &mut m, Vec::new());
        let open = (0..60).map(|_| frame(&mut ui, &mut m, Vec::new()).1).last().unwrap();
        assert!(first < open && open == 72.0, "{first} then {open}");
        assert_eq!(frame(&mut ui, &mut m, vec![Key::Named(NamedKey::Enter)]).0, Some(0));
        m.closing = true;
        assert_eq!(frame(&mut ui, &mut m, vec![Key::Named(NamedKey::Enter)]).0, None);
        assert!(!m.done());
        (0..60).for_each(|_| _ = frame(&mut ui, &mut m, Vec::new()));
        assert!(m.done());
    }

    #[test]
    fn a_locked_menu_row_takes_neither_enter_nor_a_click() {
        let mut ui = Ui::new();
        let mut m = Menu { locked: vec![1], sel: 1, ..Menu::default() };
        let items = ["one".to_string(), "two".to_string()];
        let anchor = Rect::new(100.0, 300.0, 80.0, 30.0);
        let mut frame = |m: &mut Menu, keys: Vec<Key>, click: Option<usize>| {
            let row = ui.access.iter().find(|a| click.is_some_and(|i| a.key.starts_with(&format!("menu:{i}:")))).map(|a| a.rect);
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.input.keys = keys;
            (ui.input.cursor, ui.input.pressed) = (row.map(|r| Vec2::new(r.x + 4.0, r.y + 4.0)), row.is_some());
            ui.menu(m, anchor, true, 120.0, &items)
        };
        (0..60).for_each(|_| _ = frame(&mut m, Vec::new(), None));
        assert_eq!(frame(&mut m, vec![Key::Named(NamedKey::Enter)], None), None);
        assert_eq!(frame(&mut m, Vec::new(), Some(1)), None);
        assert_eq!(frame(&mut m, Vec::new(), Some(0)), Some(0));
    }

    #[test]
    fn a_menu_stays_on_its_side_while_five_rows_fit_there() {
        let mut ui = Ui::new();
        let anchor = Rect::new(100.0, 300.0, 80.0, 30.0);
        let below = |ui: &mut Ui, n: usize| {
            let items: Vec<String> = (0..n).map(|i| i.to_string()).collect();
            let mut m = Menu { t: 1.0, ..Menu::default() };
            ui.begin(Vec2::new(800.0, 550.0), 1.0, 0.016);
            ui.menu(&mut m, anchor, false, 120.0, &items);
            m.rect.y > anchor.y
        };
        assert!(below(&mut ui, 10) && below(&mut ui, 3), "six rows fit below, so ten items scroll there rather than jump above");
    }

    #[test]
    fn a_menu_row_led_by_the_orb_mark_draws_the_orb() {
        let mut ui = Ui::new();
        let mut m = Menu::default();
        let items = [format!("{}Loading…", orb::ORB)];
        let quads = (0..30).map(|_| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.menu(&mut m, Rect::new(100.0, 300.0, 80.0, 30.0), true, 120.0, &items);
            ui.quads.len()
        });
        assert!(quads.last().unwrap() > 50, "the orb's dots");
        assert!(ui.access.iter().any(|a| a.label == "Loading…"), "the mark is not read out");
    }

    #[test]
    fn dragging_over_a_label_selects_its_text() {
        let mut ui = Ui::new();
        let draw = |ui: &mut Ui, x: f32, pressed: bool, down: bool| {
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(Vec2::new(x, 108.0)), pressed, down);
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.selectable("hello world\nsecond line", Vec2::new(100.0, 100.0), 14.0, TEXT, Font::Text, 0.0, None)
        };
        let extent = draw(&mut ui, 100.0, true, true);
        draw(&mut ui, 100.0 + extent.x + 20.0, false, true);
        let s = ui.selection.as_ref().unwrap();
        let picked = selected_text(&ui.cache[&s.key].buffer, (s.anchor.line, s.anchor.index), (s.head.line, s.head.index), None);
        assert_eq!(picked, "hello world");
        assert_eq!(selected_text(&ui.cache[&s.key].buffer, (0, 6), (1, 6), None), "world\nsecond");
        assert_eq!(ui.quads.len(), 1, "one highlight for the selected line");
        draw(&mut ui, 5.0, true, true);
        assert!(ui.selection.is_none(), "a press elsewhere clears it");
        ui.input.double = true;
        draw(&mut ui, 100.0 + extent.x * 0.25, true, true);
        let s = ui.selection.as_ref().unwrap();
        assert_eq!((s.anchor.index, s.head.index), (0, 5), "a double click selects the word");
        ui.input.double = false;
        draw(&mut ui, 100.0 + extent.x * 0.8, false, true);
        let s = ui.selection.as_ref().unwrap();
        assert_eq!((s.anchor.index, s.head.index), (0, 11), "dragging on from a double click selects by word");
        ui.input.mods = ModifiersState::SHIFT;
        draw(&mut ui, 0.0, false, false);
        let keyed = |ui: &mut Ui, keys: Vec<Key>| {
            ui.input.keys = keys;
            draw(ui, 0.0, false, false);
            ui.selection.as_ref().map(|s| (s.anchor.index, s.head.line, s.head.index))
        };
        assert_eq!(keyed(&mut ui, vec![Key::Named(NamedKey::ArrowLeft)]), Some((0, 0, 10)), "Shift+Left pulls the end of the selection back");
        assert_eq!(keyed(&mut ui, vec![Key::Named(NamedKey::ArrowDown), Key::Named(NamedKey::End)]), Some((0, 1, 11)));
        assert!(ui.input.keys.is_empty(), "the text field does not get those keys");
        ui.input.mods |= ModifiersState::CONTROL;
        assert_eq!(keyed(&mut ui, vec![Key::Named(NamedKey::ArrowLeft)]), Some((0, 1, 7)), "with Ctrl it moves by a word");
        assert_eq!(keyed(&mut ui, vec![Key::Text("a".into())]), None, "typing lets the selection go");
        assert_eq!(ui.input.keys.len(), 1, "and the text field gets the letter");
        assert_eq!(word_at("go to src/main.rs now", 8), (6, 9));
    }

    #[test]
    fn a_selection_stays_on_the_copy_it_was_made_on() {
        let mut ui = Ui::new();
        let draw = |ui: &mut Ui, x: f32, pressed: bool| {
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(Vec2::new(x, 108.0)), pressed, true);
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.selectable("Hook changed Bash", Vec2::new(100.0, 100.0), 14.0, TEXT, Font::Text, 0.0, None);
            ui.selectable("Hook changed Bash", Vec2::new(100.0, 200.0), 14.0, TEXT, Font::Text, 0.0, None);
        };
        draw(&mut ui, 100.0, true);
        draw(&mut ui, 160.0, false);
        assert_eq!(ui.quads.len(), 1, "only the dragged copy is highlighted");
    }

    #[test]
    fn a_hint_shows_once_the_cursor_rests_on_its_control() {
        let mut ui = Ui::new();
        let target = Rect::new(100.0, 100.0, 30.0, 30.0);
        let frame = |ui: &mut Ui, at: Vec2| {
            ui.input.cursor = Some(at);
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.1);
            ui.text("under the hint", Vec2::new(80.0, 70.0), 12.0, TEXT, Font::Text, None);
            ui.hint(target, "Pin chat (Ctrl+P)");
            ui.hint(Rect::new(200.0, 100.0, 30.0, 30.0), "Settings (Ctrl+,)");
            ui.hints();
            (ui.quads.len(), ui.texts.len())
        };
        assert_eq!(frame(&mut ui, Vec2::new(110.0, 110.0)), (0, 1), "not at once");
        let shown = (0..6).map(|_| frame(&mut ui, Vec2::new(110.0, 110.0))).last().unwrap();
        assert!(shown.0 == 1 && shown.1 > 2, "a card, its text, and the label under it cut around the card: {shown:?}");
        frame(&mut ui, Vec2::new(300.0, 300.0));
        assert_eq!(frame(&mut ui, Vec2::new(300.0, 300.0)), (0, 1), "gone soon after the cursor leaves");
        assert_eq!(frame(&mut ui, Vec2::new(210.0, 110.0)).0, 1, "a neighbour's hint shows at once while the last one is warm");
        (0..6).for_each(|_| _ = frame(&mut ui, Vec2::new(300.0, 300.0)));
        assert_eq!(frame(&mut ui, Vec2::new(110.0, 110.0)), (0, 1), "and waits again once it has cooled");
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.1);
        let size = ui.columns("5h\t8%\t\u{E72C}2h\nFable\t100%\t\u{E72C}3d4h\nCredits\t$1.00 / $50", Some(Vec2::ZERO), 12.0, None);
        let x: Vec<f32> = ui.texts.iter().map(|t| t.pos.x).collect();
        assert!(x[1] == x[5] && x[2] == x[6] && x[3] == x[7] && x[1] == x[9], "cells of a column start at one x: {x:?}");
        assert!(size.x > x[3] && size.y > 40.0);
        ui.dashed(Rect::new(0.0, 0.0, 120.0, 60.0));
        assert!(ui.quads.last().is_some_and(|q| q.extra[0] == 5.0 && q.extra[1] >= 4.0 && q.params[0] > 0.0), "a dashed outline is one rounded quad the shader dashes");
    }

    #[test]
    fn a_scrolled_list_fades_only_at_the_edge_that_hides_more() {
        let mut ui = Ui::new();
        let view = Rect::new(0.0, 0.0, 200.0, 100.0);
        let mut faint = |above: f32, below: f32| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.1);
            for y in [0.0, 42.0, 84.0] {
                ui.text("a row", Vec2::new(0.0, y), 12.0, TEXT, Font::Text, Some(view));
            }
            ui.soften(view, above, below);
            [0.0, 42.0, 84.0].map(|y| ui.texts.iter().filter(|t| t.pos.y == y).any(|t| t.color[3] < TEXT[3]))
        };
        assert_eq!(faint(0.0, 0.0), [false, false, false], "a list that fits");
        assert_eq!(faint(0.0, 50.0), [false, false, true], "more below");
        assert_eq!(faint(50.0, 0.0), [true, false, false], "scrolled to its end");
    }

    #[test]
    fn a_card_over_another_knows_where_not_to_bend_the_scene() {
        let mut ui = Ui::new();
        ui.panel(Rect::new(0.0, 0.0, 100.0, 100.0), 12.0, 1.0);
        ui.panel(Rect::new(80.0, 50.0, 100.0, 100.0), 12.0, 1.0);
        assert_eq!((ui.quads[0].border[2], ui.quads[1].border), (0.0, [80.0, 50.0, 100.0, 100.0]));
        ui.contrast = true;
        ui.panel(Rect::new(0.0, 0.0, 10.0, 10.0), 12.0, 1.0);
        assert_eq!((ui.quads[2].params[2], ui.quads[2].border), (1.0, [1.0; 4]), "high contrast stays solid");
    }

    #[test]
    fn rect_intersection_clips_and_empties() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(a.intersect(&Rect::new(5.0, 5.0, 10.0, 10.0)), Rect::new(5.0, 5.0, 5.0, 5.0));
        assert_eq!(a.intersect(&Rect::new(20.0, 0.0, 5.0, 5.0)).w, 0.0);
        assert!(a.contains(Vec2::new(9.9, 0.0)) && !a.contains(Vec2::new(10.0, 0.0)));
        assert!(a.overlaps(&Rect::new(9.0, 9.0, 5.0, 5.0)) && !a.overlaps(&Rect::new(10.0, 0.0, 5.0, 5.0)));
        assert_eq!(a.minus(&Rect::new(20.0, 0.0, 5.0, 5.0)), [a]);
        let left = a.minus(&Rect::new(4.0, 2.0, 3.0, 20.0));
        assert_eq!(left, [Rect::new(0.0, 0.0, 10.0, 2.0), Rect::new(0.0, 2.0, 4.0, 8.0), Rect::new(7.0, 2.0, 3.0, 8.0)]);
    }

    #[test]
    fn scroll_keeps_the_newest_rows_in_view_and_eases_back() {
        let mut ui = Ui::new();
        let view = Rect::new(0.0, 100.0, 200.0, 50.0);
        let mut s = Scroll::default();
        ui.begin(Vec2::new(400.0, 400.0), 1.0, 0.016);
        assert_eq!(ui.scroll(&mut s, view, 30.0), 100.0);
        assert_eq!(ui.scroll(&mut s, view, 120.0), 100.0 + 50.0 - 120.0);
        (ui.input.cursor, ui.input.scroll) = (Some(Vec2::new(10.0, 110.0)), 10.0);
        for _ in 0..200 {
            ui.scroll(&mut s, view, 120.0);
        }
        assert!((ui.scroll(&mut s, view, 120.0) - 100.0).abs() < 0.5, "wheel up stops at the first row");
    }

    #[test]
    fn a_wheel_that_turns_back_moves_the_list_back_at_once() {
        let mut ui = Ui::new();
        let view = Rect::new(0.0, 100.0, 200.0, 50.0);
        let mut s = Scroll::default();
        ui.begin(Vec2::new(400.0, 400.0), 1.0, 0.016);
        ui.input.cursor = Some(Vec2::new(10.0, 110.0));
        ui.input.scroll = 4.0;
        (0..5).for_each(|_| _ = ui.scroll(&mut s, view, 900.0));
        let was = ui.scroll(&mut s, view, 900.0);
        ui.input.scroll = -1.0;
        assert!(ui.scroll(&mut s, view, 900.0) < was, "down goes down even while the list still eases up");
        let was = ui.scroll_top(&mut s, view, 900.0);
        ui.input.scroll = -2.0;
        assert!(ui.scroll_top(&mut s, view, 900.0) < was);
        let was = ui.scroll_top(&mut s, view, 900.0);
        ui.input.scroll = 1.0;
        assert!(ui.scroll_top(&mut s, view, 900.0) > was);
    }

    #[test]
    fn wrapped_text_is_taller_than_one_line() {
        let mut ui = Ui::new();
        let one = ui.wrapped_height("short", 14.0, 400.0);
        let many = ui.wrapped_height(&"several words that will not fit ".repeat(8), 14.0, 120.0);
        assert!(many >= one * 3.0, "{one} vs {many}");
    }

    #[test]
    fn bundled_fonts_load_with_even_digits_and_a_medium_label() {
        let mut ui = Ui::new();
        for family in ["Inter", "Literata"] {
            assert!(ui.fonts.db().faces().any(|f| f.families.iter().any(|(n, _)| n == family)), "{family} is bundled");
        }
        let (ones, zeros) = (ui.measure("1111", 14.0, Font::Text), ui.measure("0000", 14.0, Font::Text));
        assert!((ones - zeros).abs() < 0.5, "digits share one width: {ones} vs {zeros}");
        let (label, text) = (ui.measure("Messages", 14.0, Font::Label), ui.measure("Messages", 14.0, Font::Text));
        assert!(label > text, "medium sets wider than regular: {label} vs {text}");
        let (hyphen, zero) = (ui.measure("-", 100.0, Font::Text), ui.measure("0", 100.0, Font::Text));
        assert!(hyphen < zero * 0.8, "a hyphen is not set as wide as a digit: {hyphen} vs {zero}");
    }
}
