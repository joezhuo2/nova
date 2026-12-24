use super::*;
use crate::voice::Speech;

#[cfg(windows)]
pub(super) const ROWS: &[[&str; 2]] = &[
    ["Microphone", "What dictation and voice chat listen to. A microphone that is not connected gives way to the system default"],
    ["Pause that ends a phrase", "How long you are silent before dictation settles your words, and before voice chat sends them"],
    ["Reading voice", "The Windows voice that reads replies aloud in voice chat. Windows Settings > Time & language > Speech adds more"],
    ["Reading speed", "How fast replies are read aloud"],
    ["Reading volume", "How loud replies are read aloud, as a share of the Windows volume"],
    ["Try the voice", "Reads one sentence aloud with the voice, speed and volume above"],
];
#[cfg(unix)]
pub(super) const ROWS: &[[&str; 2]] = &[];
const KEYS: [&str; 6] = ["microphone", "voice-pause", "reading-voice", "reading-speed", "reading-volume", "try-voice"];
const PAUSES: [(&str, i64); 6] = [("0.5 s", 500), ("0.8 s", 800), ("1 s", 1000), ("1.5 s", 1500), ("2 s", 2000), ("3 s", 3000)];
const SPEEDS: [(&str, i64); 7] = [("0.5×", -6), ("0.75×", -3), ("1×", 0), ("1.25×", 2), ("1.5×", 4), ("2×", 6), ("2.5×", 8)];
const VOLUMES: [(&str, i64); 4] = [("100%", 100), ("75%", 75), ("50%", 50), ("25%", 25)];
const DEFAULT: &str = "System default";
const SAMPLE: &str = "This is how Nova reads a reply aloud.";

fn near(list: &[(&str, i64)], now: i64) -> (Vec<String>, usize) {
    (list.iter().map(|c| c.0.to_string()).collect(), (0..list.len()).min_by_key(|&k| (list[k].1 - now).abs()).unwrap_or(0))
}

fn named(list: Option<&[(String, String)]>, now: &str, gone: &str) -> (Vec<String>, usize) {
    let mut names: Vec<String> = [DEFAULT.to_string()].into_iter().chain(list.into_iter().flatten().map(|c| c.0.clone())).collect();
    let at = if now.is_empty() { Some(0) } else { list.into_iter().flatten().position(|c| c.1 == now).map(|k| k + 1) };
    if at.is_none() {
        names.push(if list.is_some() { gone } else { "Looking…" }.into());
    }
    (names.clone(), at.unwrap_or(names.len() - 1))
}

impl Shell {
    fn voice_choices(&self, which: usize, found: Option<&crate::voice::Found>) -> (Vec<String>, usize) {
        let v = &self.config.voice;
        match which {
            0 => named(found.map(|f| &f.mics[..]), &v.mic, "Not connected"),
            1 => near(&PAUSES, v.pause.into()),
            2 => named(found.map(|f| &f.voices[..]), &v.voice, "Not installed"),
            3 => near(&SPEEDS, v.rate.into()),
            _ => near(&VOLUMES, v.volume.into()),
        }
    }

    fn voice_choose(&mut self, which: usize, k: usize, found: Option<&crate::voice::Found>) {
        let v = &mut self.config.voice;
        let id = |list: Option<&[(String, String)]>, now: &str| match k.checked_sub(1) {
            None => String::new(),
            Some(k) => list.and_then(|l| l.get(k)).map_or(now.to_string(), |c| c.1.clone()),
        };
        match which {
            0 => v.mic = id(found.map(|f| &f.mics[..]), &v.mic),
            1 => v.pause = PAUSES[k].1 as u32,
            2 => v.voice = id(found.map(|f| &f.voices[..]), &v.voice),
            3 => v.rate = SPEEDS[k].1 as i32,
            _ => v.volume = VOLUMES[k].1 as u32,
        }
        self.config.save();
    }

    pub(super) fn voice_row(&mut self, ui: &mut Ui, p: &mut Panel, which: usize, at: remote_rows::At) {
        let remote_rows::At { i, label, r, shown, view, busy, picked, anchored } = at;
        let ([name, tip], node) = (ROWS[which], ui.access.len());
        if ui.hovered(shown) {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        if !busy {
            ui.hint(shown, tip);
        }
        if which == 5 {
            self.sample.take_if(|s| s.done());
            let (small, said) = (ui.px(12.0), if self.sample.is_some() { "Stop" } else { "Play" });
            let w = ui.measure(said, small, Font::Text) + ui.px(16.0);
            let key = Rect::new(label.x + label.w - w, r.y + ui.px(S4), w, r.h - ui.px(S8));
            ui.fill(key.intersect(&view), ui.px(ROUND), super::super::KEY);
            ui.text_in(said, Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
            row_name(ui, name, label, key.x, TEXT, view);
            ui.describe(KEYS[which], Role::Button, format!("{said}: {name}"), shown);
            if picked && self.sample.take().is_none() {
                self.sample = Some(Speech::say(SAMPLE.into(), self.config.voice.clone()));
            }
            return;
        }
        let (names, sel) = self.voice_choices(which, crate::voice::found().as_ref());
        let used = ui.measure(name, ui.px(14.0), Font::Text).min(label.w * 0.5);
        let value = ui.fit(&names[sel], ui.px(12.0), Font::Text, label.w - used - ui.px(48.0));
        let anchor = choice_chip(ui, &value, label, r, view);
        row_name(ui, name, label, anchor.x, TEXT, view);
        ui.describe(KEYS[which], Role::ComboBox, name, shown);
        ui.access[node].value = Some(names[sel].clone());
        if picked && !busy && (which == 0 || which == 2) {
            crate::voice::look();
        }
        Self::remote_menu(p, i, anchor, sel, picked && !busy, anchored);
    }

    pub(super) fn voice_menu(&mut self, ui: &mut Ui, p: &mut Panel, which: usize, seen: bool, view: Rect) {
        let Some((c, anchor, mut menu)) = p.menu.take() else { return };
        let found = crate::voice::found();
        let items = self.voice_choices(which, found.as_ref()).0;
        let widest = items.iter().map(|i| ui.measure(i, ui.px(13.0), Font::Text)).fold(0.0, f32::max);
        let picked = ui.menu(&mut menu, anchor, false, widest.max(ui.px(120.0)) + ui.px(S32), &items);
        menu.closing |= picked.is_some() || !seen || ui.key(NamedKey::Escape) || strayed(ui, &menu, Rect::new(view.x, anchor.y - ui.px(S4), view.w, ui.px(ROW)));
        if let Some(k) = picked {
            self.voice_choose(which, k, found.as_ref());
        }
        if !menu.done() {
            p.menu = Some((c, anchor, menu));
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_voice_rows_keep_what_you_pick_and_a_missing_device_is_said() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.toggle_settings(&mut ui);
        shell.settings_tab = SETTINGS_TABS.iter().position(|t| *t == "Voice").unwrap();
        let draw = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            ui.input.keys = keys;
            shell.build(ui, View { store: &Store::default(), now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        };
        (0..120).for_each(|_| draw(&mut ui, &mut shell, Vec::new()));
        assert!(ui.access.iter().any(|a| a.key == "heading:Reading aloud"));
        let said = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).and_then(|a| a.value.clone()).unwrap();
        assert_eq!(["microphone", "voice-pause", "reading-voice", "reading-speed", "reading-volume"].map(|k| said(&ui, k)), [DEFAULT, "0.8 s", DEFAULT, "1×", "100%"]);
        let found = crate::voice::Found { mics: vec![("Desk mic".into(), "m1".into())], voices: vec![("Zira".into(), "v1".into())] };
        [(0, 1), (1, 4), (2, 1), (3, 5), (4, 2)].into_iter().for_each(|(row, k)| shell.voice_choose(row, k, Some(&found)));
        assert_eq!(shell.config.voice, crate::voice::Setup { mic: "m1".into(), voice: "v1".into(), rate: 6, volume: 50, pause: 2000 });
        let gone = shell.voice_choices(0, Some(&crate::voice::Found::default()));
        assert_eq!(gone, (vec![DEFAULT.into(), "Not connected".into()], 1));
        shell.voice_choose(0, 1, Some(&crate::voice::Found::default()));
        assert_eq!(shell.config.voice.mic, "m1", "the line for a missing microphone changes nothing");
        shell.voice_choose(0, 0, None);
        assert!(shell.config.voice.mic.is_empty());
        let words = shell.setting_rows(&ui);
        let row = words.voice_row;
        assert!(shell.setting_words(row, [words.colors, words.launch, words.items], &words.color_rows, &words.logins, &words.model_rows).starts_with("Microphone"));
        assert!(subheading(words.launch, words.fade_row, words.colors, [words.launch, words.limits, usize::MAX], [0; 5]) == Some("Agents") && item_key(words.colors, words.color_rows.len()) == "color:0");
    }
}
