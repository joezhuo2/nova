use super::{Quad, Rect, Ui, ROUND, S12, S16};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{Receiver, Sender, channel};

const KEEP: f32 = 60.0;
const FRAME_PIXELS: i64 = 1 << 20;
const FADE: f32 = super::anim::FAST;

pub struct Raster {
    pub w: u32,
    pub h: u32,
    pub pixels: Vec<u8>,
    pub meta: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tex {
    pub key: u64,
    pub w: u32,
    pub h: u32,
    pub meta: [f32; 2],
    pub fade: f32,
}

#[derive(Debug, PartialEq)]
pub enum Look {
    Ready(Tex),
    Pending,
    Failed,
}

enum State {
    Waiting(f32),
    Pending,
    Ready(Tex, f32),
    Failed,
}

struct Entry {
    state: State,
    used: f32,
    family: u64,
}

/// The pictures the pop-up viewer steps through, and the one it shows.
#[derive(Default)]
pub struct Viewer {
    pub items: Vec<String>,
    pub at: usize,
    closing: bool,
}

impl Viewer {
    pub fn new(items: Vec<String>, at: usize) -> Self {
        Viewer { items, at, closing: false }
    }
}

/// A sent message's words without its image paths, and those images.
pub type Attached = (String, Vec<std::path::PathBuf>);

pub type Job = Box<dyn FnOnce() -> Option<Raster> + Send>;

/// Pictures made off the UI thread, kept as textures while they are drawn and dropped a while after.
pub struct Media {
    entries: HashMap<u64, Entry>,
    latest: HashMap<u64, u64>,
    jobs: Option<Sender<(u64, Job)>>,
    done: (Sender<(u64, Option<Raster>)>, Receiver<(u64, Option<Raster>)>),
    pub uploads: Vec<(u64, Raster)>,
    pub dropped: Vec<u64>,
    pub changed: u64,
    pub looks: u64,
    attached: HashMap<u64, Option<std::rc::Rc<Attached>>>,
    /// The interface's fonts, shared with the diagram renderer.
    pub fonts: Option<std::sync::Arc<glyphon::fontdb::Database>>,
}

impl Default for Media {
    fn default() -> Self {
        Media { entries: HashMap::new(), latest: HashMap::new(), jobs: None, done: channel(), uploads: Vec::new(), dropped: Vec::new(), changed: 0, looks: 0, attached: HashMap::new(), fonts: None }
    }
}

/// The largest side a picture may have, inside every GPU's texture limit.
pub const SIDE: u32 = 4096;

fn run(job: Job) -> Option<Raster> {
    let fits = |r: &Raster| (1..=SIDE).contains(&r.w) && (1..=SIDE).contains(&r.h) && r.pixels.len() == (r.w * r.h * 4) as usize;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).ok().flatten().filter(fits)
}

impl Media {
    /// The picture for `key`, starting `job` once it has been asked for `settle` seconds; `alone` runs it on its own
    /// thread so a slow download does not hold up the rest. While it is made, the last picture of the same `family` stands in.
    pub fn look(&mut self, key: u64, family: u64, time: f32, settle: f32, alone: bool, job: impl FnOnce() -> Job) -> Look {
        self.looks += 1;
        let e = self.entries.entry(key).or_insert(Entry { state: State::Waiting(time), used: time, family });
        e.used = time;
        if matches!(e.state, State::Waiting(t) if time - t >= settle) {
            e.state = State::Pending;
            let done = self.done.0.clone();
            if alone {
                let job = job();
                std::thread::spawn(move || _ = done.send((key, run(job))));
            } else {
                let jobs = self.jobs.get_or_insert_with(|| {
                    let (tx, rx) = channel::<(u64, Job)>();
                    std::thread::spawn(move || rx.into_iter().for_each(|(key, job)| _ = done.send((key, run(job)))));
                    tx
                });
                _ = jobs.send((key, job()));
            }
        }
        match self.entries[&key].state {
            State::Ready(tex, since) => Look::Ready(Tex { fade: ((time - since) / FADE).clamp(0.0, 1.0), ..tex }),
            State::Failed => Look::Failed,
            _ => match self.latest.get(&family).and_then(|k| self.entries.get_mut(k)) {
                Some(Entry { state: State::Ready(tex, _), used, .. }) => {
                    *used = time;
                    Look::Ready(Tex { fade: 1.0, ..*tex })
                }
                _ => Look::Pending,
            },
        }
    }

    /// The newest picture made for `family`, kept in use.
    pub fn latest(&mut self, family: u64, time: f32) -> Option<Tex> {
        let e = self.entries.get_mut(self.latest.get(&family)?)?;
        e.used = time;
        match e.state {
            State::Ready(tex, since) => Some(Tex { fade: ((time - since) / FADE).clamp(0.0, 1.0), ..tex }),
            _ => None,
        }
    }

    pub fn poll(&mut self, time: f32) {
        let mut room = FRAME_PIXELS;
        while room > 0 {
            let Ok((key, raster)) = self.done.1.try_recv() else { break };
            room -= raster.as_ref().map_or(0, |r| (r.w * r.h) as i64);
            let Some(e) = self.entries.get_mut(&key) else { continue };
            self.changed += 1;
            e.state = match raster {
                Some(r) => {
                    // a new size of a picture already shown replaces it without fading in again
                    let since = if self.latest.insert(e.family, key).is_some() { time - FADE } else { time };
                    let tex = Tex { key, w: r.w, h: r.h, meta: r.meta, fade: 0.0 };
                    self.uploads.push((key, r));
                    State::Ready(tex, since)
                }
                None => State::Failed,
            };
        }
    }

    /// Asks for every picture again, after the GPU that held them is gone.
    pub fn forget(&mut self) {
        self.entries.clear();
        self.latest.clear();
        self.uploads.clear();
        self.dropped.clear();
        self.changed += 1;
    }

    fn only(&mut self, family: u64, key: u64) {
        let dropped = &mut self.dropped;
        self.entries.retain(|k, e| {
            let keep = e.family != family || *k == key || !matches!(e.state, State::Ready(..));
            if !keep {
                dropped.push(*k);
            }
            keep
        });
    }

    pub fn trim(&mut self, time: f32) {
        let dropped = &mut self.dropped;
        self.entries.retain(|key, e| {
            let keep = time - e.used < KEEP || matches!(e.state, State::Pending);
            if !keep && matches!(e.state, State::Ready(..)) {
                dropped.push(*key);
            }
            keep
        });
        let entries = &self.entries;
        self.latest.retain(|_, key| entries.contains_key(key));
    }
}

/// What a picture is called: its file name, or "Picture" for one kept from a tool, whose file name is only a hash.
fn title(target: &str) -> String {
    if std::path::Path::new(target).parent().is_some_and(|p| p.ends_with("nova/shots")) {
        return "Picture".into();
    }
    target.rsplit(['/', '\\']).next().unwrap_or_default().into()
}

fn web(src: &str) -> bool {
    src.starts_with("https://") || src.starts_with("http://")
}

pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => (out.push(byte), i += 3),
            (c, _) => (out.push(c), i += 1),
        };
    }
    String::from_utf8_lossy(&out).into()
}

/// Where an image in a message lives: a web address as written, or a file path with a relative one taken from `folder`.
pub fn locate(src: &str, folder: &std::path::Path) -> String {
    if web(src) {
        return src.into();
    }
    let Some(url) = src.get(..5).filter(|s| s.eq_ignore_ascii_case("file:")).map(|_| unescape(&src[5..])) else { return folder.join(unescape(src)).to_string_lossy().into() };
    let here = |p: &str| p.get(..10).is_some_and(|h| h[..9].eq_ignore_ascii_case("localhost") && h.ends_with(['/', '\\']));
    if cfg!(windows) {
        let bare = url.trim_start_matches(['/', '\\']);
        let bare = if here(bare) { bare[9..].trim_start_matches(['/', '\\']) } else { bare };
        return match bare.as_bytes() {
            [d, b':' | b'|', rest @ ..] if d.is_ascii_alphabetic() => format!("{}:{}", &bare[..1], &bare[bare.len() - rest.len()..]),
            _ => format!("//{bare}"),
        };
    }
    let bare = url.strip_prefix("//").unwrap_or(&url);
    folder.join(if here(bare) { &bare[9..] } else { bare }).to_string_lossy().into()
}

pub fn far(path: &str, folder: &std::path::Path) -> bool {
    let share = |p: &str| cfg!(windows) && matches!(p.as_bytes(), [b'/' | b'\\', b'/' | b'\\' | b'?', ..]);
    share(path) && !(share(&folder.to_string_lossy()) && std::path::Path::new(path).starts_with(folder))
}

const VIDEO_EXTS: [&str; 6] = ["mp4", "webm", "mov", "mkv", "avi", "m4v"];

pub fn video(src: &str) -> bool {
    let path = src.split(['?', '#']).next().unwrap_or_default();
    path.rsplit_once('.').is_some_and(|(_, e)| VIDEO_EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn frame(target: &str) -> Option<Vec<u8>> {
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.args(["-v", "error", "-ss", "0.5", "-i", target, "-frames:v", "1", "-f", "image2pipe", "-vcodec", "png", "-"]);
    cmd.stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let out = cmd.output().ok()?;
    (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
}

fn decode(bytes: &[u8]) -> Option<Raster> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(16_384), Some(16_384), Some(256 << 20));
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let meta = [img.width() as f32, img.height() as f32];
    let img = if img.width() > 2048 || img.height() > 1024 { img.thumbnail(2048, 1024) } else { img }.into_rgba8();
    Some(Raster { w: img.width(), h: img.height(), pixels: img.into_raw(), meta })
}

const MAX_BYTES: &str = "25000000";

fn fetch(target: &str) -> Option<Vec<u8>> {
    if web(target) {
        return crate::update::curl(&["--max-time", "30", "--max-filesize", MAX_BYTES, "--proto", "=http,https", target]);
    }
    let file = std::fs::File::open(target).ok()?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, MAX_BYTES.parse().ok()?), &mut bytes).ok()?;
    Some(bytes)
}

impl Ui {
    fn far(&self, target: &str) -> bool {
        far(target, self.folder.as_deref().unwrap_or(std::path::Path::new("")))
    }

    pub fn named(&mut self, src: &str) -> (String, Look) {
        let target = locate(src, self.folder.as_deref().unwrap_or(std::path::Path::new("")));
        if self.far(&target) || (self.offline && web(&target)) { (target, Look::Failed) } else { self.picture(src) }
    }

    /// The image a message names, read or downloaded and decoded off the UI thread, with where it lives.
    pub fn picture(&mut self, src: &str) -> (String, Look) {
        let target = locate(src, self.folder.as_deref().unwrap_or(std::path::Path::new("")));
        let mut hasher = super::hasher();
        ("image", &target).hash(&mut hasher);
        let key = hasher.finish();
        let job = || -> Job {
            let target = target.clone();
            Box::new(move || decode(&fetch(&target)?))
        };
        let look = self.media.look(key, key, self.time, 0.0, web(&target), job);
        (target, look)
    }

    pub fn held(&mut self, owner: &str, (key, data): &(u64, std::sync::Arc<str>)) -> Look {
        self.newest(owner, *key, || {
            let data = data.clone();
            Box::new(move || decode(&crate::agents::acp::unbase64(&data)))
        })
    }

    pub fn newest(&mut self, owner: &str, key: u64, job: impl FnOnce() -> Job) -> Look {
        let mut hasher = super::hasher();
        ("held", owner).hash(&mut hasher);
        let family = hasher.finish();
        let look = self.media.look(key, family, self.time, 0.0, false, job);
        if matches!(look, Look::Ready(tex) if tex.key == key) {
            self.media.only(family, key);
        }
        look
    }

    pub fn poster(&mut self, src: &str) -> (String, Look) {
        let target = locate(src, self.folder.as_deref().unwrap_or(std::path::Path::new("")));
        let mut hasher = super::hasher();
        ("poster", &target).hash(&mut hasher);
        let key = hasher.finish();
        if web(&target) || self.far(&target) {
            return (target, Look::Failed);
        }
        let job = || -> Job {
            let target = target.clone();
            Box::new(move || decode(&frame(&target)?))
        };
        let look = self.media.look(key, key, self.time, 0.0, true, job);
        (target, look)
    }

    /// The images a sent message names, looked for on disk once per message.
    pub fn attached(&mut self, text: &str) -> Option<std::rc::Rc<Attached>> {
        let mut hasher = super::hasher();
        text.hash(&mut hasher);
        let find = || {
            let own = |text: &str| {
                let (mut kept, mut found, mut own) = (String::new(), Vec::new(), String::new());
                for line in text.split_inclusive('\n').chain([">"]) {
                    if !line.trim_start().starts_with('>') {
                        own.push_str(line);
                        continue;
                    }
                    let (rest, images) = super::bar::take_images(&std::mem::take(&mut own));
                    kept.push_str(&rest);
                    kept.push_str(line);
                    found.extend(images);
                }
                kept.pop();
                (kept, found)
            };
            if let Some((said, pictures)) = crate::marks::shown(text) {
                let (kept, mut found) = own(&said);
                found.extend(pictures.iter().flat_map(|p| super::bar::take_images(p).1));
                return Some(std::rc::Rc::new((kept.trim_end().to_string(), found)));
            }
            let (kept, found) = own(text);
            (!found.is_empty()).then(|| std::rc::Rc::new((kept.trim_end().to_string(), found)))
        };
        self.media.attached.entry(hasher.finish()).or_insert_with(find).clone()
    }

    /// The picture the viewer holds, as large as the window allows over a dimmed window. Esc or a click beside it
    /// closes it, the arrow keys and the side buttons step through its pictures, Open hands it to the system.
    pub fn viewer(&mut self) {
        use super::Font;
        use winit::keyboard::NamedKey;
        let Some(mut v) = self.viewer.take().filter(|v| !v.items.is_empty()) else { return };
        let n = v.items.len();
        v.closing |= self.key(NamedKey::Escape);
        let step = self.key(NamedKey::ArrowRight) as usize + if self.key(NamedKey::ArrowLeft) { n - 1 } else { 0 };
        self.input.keys.clear();
        let t = super::anim::bezier(super::anim::EASE, self.transition("viewer", !v.closing, FADE));
        if v.closing && t <= 0.0 {
            return;
        }
        let all = Rect::new(0.0, 0.0, self.size.x, self.size.y);
        let alpha = std::mem::replace(&mut self.alpha, t);
        self.fill(all, 0.0, super::veil(super::SCRIM, 0.8));
        self.texts.iter_mut().for_each(|x| x.color[3] = (x.color[3] as f32 * (1.0 - 0.8 * t)) as u8);
        self.hits.push(all);
        let (size, edge, row, side) = (self.px(13.0), self.px(64.0), self.px(28.0), self.px(36.0));
        let room = Rect::new(edge, edge, (self.size.x - edge * 2.0).max(1.0), (self.size.y - edge * 2.0 - row).max(1.0));
        let target = v.items[v.at.min(n - 1)].clone();
        let name = title(&target);
        let src = if web(&target) { target.clone() } else { target.replace('%', "%25") };
        let mut frame = Rect::new(room.x + (room.w - self.px(240.0)) * 0.5, room.y + (room.h - self.px(120.0)) * 0.5, self.px(240.0), self.px(120.0));
        match self.picture(&src).1 {
            Look::Ready(tex) => {
                let (w, h) = (tex.meta[0].max(1.0) * self.scale, tex.meta[1].max(1.0) * self.scale);
                let fit = (room.w / w).min(room.h / h).min(1.0);
                let grow = 0.96 + 0.04 * t;
                let (w, h) = ((w * fit * grow).round(), (h * fit * grow).round());
                frame = Rect::new((room.x + (room.w - w) * 0.5).round(), (room.y + (room.h - h) * 0.5).round(), w, h);
                self.occlude(frame);
                self.texture(&tex, frame, all, [1.0; 4], self.px(ROUND));
            }
            look => {
                self.occlude(frame);
                self.fill(frame, self.px(ROUND), super::KEY);
                let said = if look == Look::Pending { "Loading the picture…" } else { "This picture could not be read" };
                let w = self.measure(said, size, Font::Text);
                self.text_in(said, Rect { x: frame.x + (frame.w - w) * 0.5, ..frame }, size, super::DIM, Font::Text, None);
            }
        }
        self.describe("viewer", accesskit::Role::Image, format!("{name}, picture {} of {n}. Esc closes", v.at + 1), frame);
        let label = if n > 1 { format!("{name}   {} of {n}", v.at + 1) } else { name };
        let (lw, ow) = (self.measure(&label, size, Font::Text), self.measure("Open", size, Font::Label) + self.px(20.0));
        let line = Rect::new(((self.size.x - lw - ow - self.px(12.0)) * 0.5).round(), frame.y + frame.h + self.px(S12), lw + ow + self.px(12.0), row);
        self.occlude(line);
        self.text_in(&label, line, size, super::TEXT, Font::Text, None);
        let open = Rect { x: line.x + lw + self.px(12.0), w: ow, ..line };
        self.fill(open, self.px(ROUND), if self.hovered(open) { super::HOVER } else { super::KEY });
        self.text_in("Open", Rect { x: open.x + self.px(S12), ..open }, size, super::TEXT, Font::Label, None);
        self.hint(open, "Open it in its own app");
        self.describe("viewer-open", accesskit::Role::Button, "Open the picture in its own app", open);
        let mut used = self.hovered(frame) || self.hovered(open);
        if self.clicked(open) {
            (self.link, v.closing) = (Some(target), true);
        }
        let mut step = step;
        for (key, icon, tip, x, by) in [("viewer-back", "\u{E76B}", "Picture before (Left)", self.px(14.0), n - 1), ("viewer-next", "\u{E76C}", "Next picture (Right)", self.size.x - side - self.px(S16), 1)].into_iter().filter(|_| n > 1) {
            let b = Rect::new(x, ((self.size.y - side) * 0.5).round(), side, side);
            self.occlude(b);
            self.fill(b, side * 0.5, if self.hovered(b) { super::HOVER } else { super::KEY });
            let w = self.measure(icon, size, Font::Icon);
            self.text_in(icon, Rect { x: (b.x + (b.w - w) * 0.5).round(), ..b }, size, super::TEXT, Font::Icon, None);
            self.hint(b, tip);
            self.describe(key, accesskit::Role::Button, tip, b);
            used |= self.hovered(b);
            if self.clicked(b) {
                step += by;
            }
        }
        v.at = (v.at + step) % n;
        v.closing |= self.input.pressed && !used;
        self.input.pressed = false;
        self.alpha = alpha;
        self.viewer = Some(v);
    }

    /// Picture `k` of `all` filling `rect` with its middle, or an icon in its place; a click enlarges it in the viewer.
    pub fn tile(&mut self, all: &[std::path::PathBuf], k: usize, rect: Rect, clip: Rect) {
        let path = &all[k];
        let shown = rect.intersect(&clip);
        if shown.h < 1.0 || shown.w < 1.0 {
            return;
        }
        let name = title(&path.to_string_lossy());
        match self.picture(&path.to_string_lossy().replace('%', "%25")).1 {
            Look::Ready(tex) => {
                let (w, h) = (tex.w as f32, tex.h as f32);
                let k = (rect.w / w).max(rect.h / h);
                let full = Rect::new(rect.x + (rect.w - w * k) * 0.5, rect.y + (rect.h - h * k) * 0.5, w * k, h * k);
                self.texture(&tex, full, shown, [1.0; 4], self.px(ROUND));
            }
            _ => {
                self.fill(shown, self.px(ROUND), super::KEY);
                let size = self.px(16.0);
                let w = self.measure(super::icons::IMAGE, size, super::Font::Icon);
                self.text_in(super::icons::IMAGE, Rect { x: rect.x + (rect.w - w) * 0.5, ..rect }, size, super::DIM, super::Font::Icon, Some(shown));
            }
        }
        self.hint(shown, &format!("{name}, click to enlarge"));
        self.describe(format!("attached:{}", path.display()), accesskit::Role::Image, format!("Image {name}, click to enlarge"), shown);
        if self.clicked(shown) {
            self.viewer = Some(Viewer::new(all.iter().map(|p| p.to_string_lossy().into_owned()).collect(), k));
        }
    }

    /// Draws `tex` stretched over `rect`, cut to `clip`, multiplied by `tint` and faded with the card.
    pub fn texture(&mut self, tex: &Tex, rect: Rect, clip: Rect, tint: [f32; 4], radius: f32) {
        let v = rect.intersect(&clip);
        if v.w <= 0.0 || v.h <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let uv = [(v.x - rect.x) / rect.w, (v.y - rect.y) / rect.h, (v.x + v.w - rect.x) / rect.w, (v.y + v.h - rect.y) / rect.h];
        self.textured.push((self.quads.len() as u32, tex.key));
        self.quads.push(Quad { rect: [v.x, v.y, v.w, v.h], color: tint, border: uv, params: [radius, 0.0, 0.0, self.alpha * tex.fade], extra: [3.0, 0.0, 0.0, 0.0] });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot() -> Job {
        Box::new(|| Some(Raster { w: 1, h: 1, pixels: vec![255; 4], meta: [0.0; 2] }))
    }

    fn settle(m: &mut Media, time: f32) {
        for _ in 0..200 {
            m.poll(time);
            if m.changed > 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn a_memory_preview_asks_no_web_site_for_a_picture() {
        let mut ui = Ui::new();
        ui.offline = true;
        assert_eq!(ui.named("https://x.invalid/a.png").1, Look::Failed);
        ui.offline = false;
        assert_ne!(ui.named("https://x.invalid/a.png").1, Look::Failed);
    }

    #[test]
    fn another_computers_share_is_far_unless_the_folder_is_on_it() {
        let path = std::path::Path::new;
        for share in [r"\\host\share\a.png", "//host/share/a.png", r"\\?\UNC\host\share\a.png"] {
            assert_eq!(far(share, path("")), cfg!(windows), "{share}");
            assert_eq!(far(&locate(share, path(r"C:\app")), path(r"C:\app")), cfg!(windows), "{share}");
            assert_eq!(far(share, path(r"\\other\share")), cfg!(windows), "{share}");
        }
        for share in ["file://host/share/a.png", "file:////host/share/a.png", "FILE:///%5c%5chost/share/a.png", "file:///share/a.png"] {
            assert_eq!(far(&locate(share, path(r"C:\app")), path(r"C:\app")), cfg!(windows), "{share}");
        }
        assert_eq!(far(r"\??\UNC\host\share\a.png", path("")), cfg!(windows));
        assert!(!far(r"\\host\share\app\a.png", path(r"\\host\share\app")) && !far("C:/app/a.png", path("")) && !far("/srv/a.png", path("")));
    }

    #[test]
    fn a_picture_is_made_once_fades_in_and_is_dropped_when_unused() {
        let mut m = Media::default();
        assert_eq!(m.look(1, 1, 0.0, 0.0, false, dot), Look::Pending);
        settle(&mut m, 0.0);
        assert_eq!(m.uploads.len(), 1);
        let Look::Ready(tex) = m.look(1, 1, 0.06, 0.0, false, || panic!("made twice")) else { panic!("not ready") };
        assert!(tex.fade > 0.4 && tex.fade < 0.6, "half way through its fade: {}", tex.fade);
        assert_eq!(m.look(2, 1, 1.0, 0.0, false, || Box::new(|| None)), Look::Ready(Tex { fade: 1.0, ..tex }), "the last size stands in for a new one");
        m.trim(30.0);
        assert!(m.dropped.is_empty());
        m.trim(1.0 + KEEP);
        assert_eq!(m.dropped, [1]);
    }

    #[test]
    fn big_pictures_reach_the_gpu_one_a_frame() {
        let mut m = Media::default();
        for key in 0..3 {
            _ = m.done.0.send((key, Some(Raster { w: 2048, h: 1024, pixels: Vec::new(), meta: [0.0; 2] })));
            m.entries.insert(key, Entry { state: State::Pending, used: 0.0, family: key });
        }
        for frame in 1..=3 {
            m.poll(0.0);
            assert_eq!(m.uploads.len(), frame);
        }
    }

    #[test]
    fn only_the_newest_picture_of_a_family_is_kept() {
        let mut m = Media::default();
        for (key, family) in [(1, 1), (2, 1), (3, 2)] {
            m.look(key, family, 0.0, 0.0, false, dot);
        }
        for _ in 0..200 {
            m.poll(0.0);
            if m.changed == 3 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        m.only(1, 2);
        assert_eq!((m.dropped.as_slice(), m.entries.len()), ([1].as_slice(), 2));
    }

    #[test]
    fn a_video_is_told_by_its_extension() {
        assert!(video("C:\\clips\\a.MP4") && video("out/demo.webm") && video("https://x.com/a.mov?dl=1"));
        assert!(!video("a.png") && !video("mp4") && !video("notes.mp4.txt"));
    }

    #[test]
    fn a_job_that_fails_or_panics_says_so() {
        let mut m = Media::default();
        m.look(1, 1, 0.0, 0.0, true, || Box::new(|| panic!("bad input")));
        settle(&mut m, 0.0);
        assert_eq!(m.look(1, 1, 0.1, 0.0, false, dot), Look::Failed);
    }

    #[test]
    fn a_settling_job_waits_until_asked_for_long_enough() {
        let mut m = Media::default();
        m.look(1, 1, 0.0, 0.3, false, dot);
        m.look(1, 1, 0.2, 0.3, false, dot);
        std::thread::sleep(std::time::Duration::from_millis(50));
        m.poll(0.2);
        assert_eq!(m.changed, 0, "not started yet");
        m.look(1, 1, 0.31, 0.3, false, dot);
        settle(&mut m, 0.31);
        assert_eq!(m.changed, 1);
    }
}
