use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::time::Duration;
#[cfg(windows)]
use windows::Win32::Media::{Audio::*, Speech::*};
#[cfg(windows)]
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
#[cfg(windows)]
use windows::core::PCWSTR;

#[cfg(windows)]
const NO_MIC: &str = "Nova could not use a microphone: plug one in, and turn on Settings > Privacy & security > Microphone > Let desktop apps access your microphone";
#[cfg(windows)]
const MODELS: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";
#[cfg(windows)]
const MODEL: (&str, u64) = ("ggml-base.en.bin", 147_964_211);
const RATE: usize = 16_000;
const FRAME: usize = RATE / 50;
const LEAD: usize = 15;
const FIRST_LEAD: usize = 100;
const PAUSE: usize = 40;
const SPOKEN: usize = 8;
const CLEAR: f32 = 0.02;
#[cfg(windows)]
const FRESH: usize = RATE * 2 / 5;
const SETTLE: usize = 25;
const LONGEST: usize = RATE * 25;
#[cfg(windows)]
const SLACK: usize = 256;

pub enum Heard {
    #[cfg_attr(unix, allow(dead_code))]
    Text(String),
    #[cfg_attr(unix, allow(dead_code))]
    Partial(String),
    #[cfg_attr(unix, allow(dead_code))]
    Note(String),
    Failed(String),
}

pub struct Dictation {
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    hint: Arc<Mutex<String>>,
    heard: Receiver<Heard>,
    pub live: Option<Live>,
    pub ended: bool,
}

pub struct Live {
    pub at: (Option<char>, Option<char>),
    pub text: String,
    pub typed: f32,
    pub done: bool,
    pub shown: String,
}

impl Live {
    pub fn new(at: (Option<char>, Option<char>), text: String, done: bool) -> Self {
        Self { at, text, typed: 0.0, done, shown: String::new() }
    }

    pub fn revise(&mut self, text: String, done: bool) {
        let same = self.text.chars().zip(text.chars()).take_while(|(a, b)| a == b).count();
        (self.typed, self.text, self.done) = (self.typed.min(same as f32), text, done);
    }
}

impl Dictation {
    pub fn start(hint: String) -> Self {
        let (stop, paused, hint, (tx, heard)) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(hint)), channel());
        let (quit, held, said) = (stop.clone(), paused.clone(), hint.clone());
        std::thread::spawn(move || {
            if let Err(e) = run(&quit, &held, &said, &tx) {
                _ = tx.send(Heard::Failed(e));
            }
        });
        Self { stop, paused, hint, heard, live: None, ended: false }
    }

    pub fn finish(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn take(&mut self) -> Vec<Heard> {
        let mut got = Vec::new();
        loop {
            match self.heard.try_recv() {
                Ok(h) => got.push(h),
                Err(TryRecvError::Empty) => return got,
                Err(TryRecvError::Disconnected) => {
                    self.ended = true;
                    return got;
                }
            }
        }
    }

    pub fn pause(&self, on: bool) {
        self.paused.store(on, Ordering::Relaxed);
    }

    pub fn hint(&self, hint: String) {
        *self.hint.lock().unwrap_or_else(|e| e.into_inner()) = hint;
    }
}

#[cfg(test)]
impl Dictation {
    pub fn fake() -> (Sender<Heard>, Self) {
        let (tx, heard) = channel();
        (tx, Self { stop: Arc::default(), paused: Arc::default(), hint: Arc::default(), heard, live: None, ended: false })
    }

    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }
}

impl Drop for Dictation {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(unix)]
fn run(_: &AtomicBool, _: &AtomicBool, _: &Mutex<String>, _: &Sender<Heard>) -> Result<(), String> {
    Err("Dictation runs on Windows only, so it is not available on this system".into())
}

#[cfg(windows)]
fn run(stop: &AtomicBool, paused: &AtomicBool, hint: &Mutex<String>, tx: &Sender<Heard>) -> Result<(), String> {
    listen(&model(tx)?, mic, stop, paused, hint, tx)
}

#[cfg(windows)]
fn listen(model: &std::path::Path, mic: impl FnOnce(&Sender<Result<Vec<f32>, String>>) + Send + 'static, stop: &AtomicBool, paused: &AtomicBool, hint: &Mutex<String>, tx: &Sender<Heard>) -> Result<(), String> {
    whisper_rs::install_logging_hooks();
    let (sound, heard) = channel();
    std::thread::spawn(move || mic(&sound));
    let broken = |_| format!("Nova could not load the speech model {}: delete it to download it again", model.display());
    let whisper = whisper_rs::WhisperContext::new_with_params(model, Default::default()).map_err(broken)?;
    let mut state = whisper.create_state().map_err(broken)?;
    let (mut cut, mut shown) = (Cut::default(), 0);
    loop {
        let quit = stop.load(Ordering::Relaxed);
        let mut samples = match quit {
            true => Vec::new(),
            false => match heard.recv_timeout(Duration::from_millis(100)) {
                Ok(got) => got?,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return Err(NO_MIC.into()),
            },
        };
        for more in heard.try_iter() {
            samples.extend(more?);
        }
        if paused.load(Ordering::Relaxed) && !quit {
            (cut, shown) = (Cut::default(), 0);
            continue;
        }
        let mut said = cut.push(&samples);
        said.extend(quit.then(|| cut.flush()).flatten());
        let hint = hint.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for clip in said {
            shown = 0;
            if tx.send(Heard::Text(transcribe(&mut state, &clip, &hint, true))).is_err() {
                return Ok(());
            }
        }
        if quit {
            return Ok(());
        }
        if let Some(now) = cut.live().filter(|now| cut.voiced >= SPOKEN * 2 && now.len() >= shown + FRESH) {
            shown = now.len();
            if tx.send(Heard::Partial(transcribe(&mut state, now, &hint, false))).is_err() {
                return Ok(());
            }
        }
    }
}

#[cfg(windows)]
fn model(tx: &Sender<Heard>) -> Result<PathBuf, String> {
    static FETCH: Mutex<()> = Mutex::new(());
    let path = crate::config::dir().ok_or(crate::config::DIR_UNSET)?.join(MODEL.0);
    let whole = |p: &std::path::Path| std::fs::metadata(p).is_ok_and(|m| m.len() == MODEL.1);
    if whole(&path) && !cfg!(test) {
        return Ok(path);
    }
    if crate::config::DEMO.load(Ordering::Relaxed) || cfg!(test) {
        return Err("The demo downloads no speech model, so dictation is off here".into());
    }
    _ = tx.send(Heard::Note("Downloading the speech model…".into()));
    let _one = FETCH.lock().unwrap_or_else(|e| e.into_inner());
    if whole(&path) {
        return Ok(path);
    }
    let part = path.with_extension("part");
    _ = path.parent().map(std::fs::create_dir_all);
    let (to, url) = (part.to_string_lossy().into_owned(), format!("{MODELS}{}", MODEL.0));
    let fetch = std::thread::spawn(move || crate::update::curl(&["--max-time", "3600", "-o", &to, &url]).is_some());
    while !fetch.is_finished() {
        std::thread::sleep(Duration::from_millis(500));
        let got = std::fs::metadata(&part).map_or(0, |m| m.len());
        _ = tx.send(Heard::Note(format!("Downloading the speech model, {}% of {} MB…", got * 100 / MODEL.1, MODEL.1 / 1_000_000)));
    }
    if fetch.join().unwrap_or(false) && whole(&part) && std::fs::rename(&part, &path).is_ok() {
        _ = tx.send(Heard::Note("Speech model downloaded, listening".into()));
        return Ok(path);
    }
    _ = std::fs::remove_file(&part);
    Err(format!("Nova could not download the speech model from {MODELS}{}: check your connection and try again", MODEL.0))
}

#[cfg(windows)]
fn mic(sound: &Sender<Result<Vec<f32>, String>>) {
    unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
    if let Err(e) = capture(sound) {
        _ = sound.send(Err(e.into()));
    }
    unsafe { CoUninitialize() };
}

#[cfg(windows)]
fn capture(sound: &Sender<Result<Vec<f32>, String>>) -> Result<(), &'static str> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|_| NO_MIC)?;
        let client: IAudioClient = devices.GetDefaultAudioEndpoint(eCapture, eConsole).and_then(|d| d.Activate(CLSCTX_ALL, None)).map_err(|_| NO_MIC)?;
        let format = WAVEFORMATEX { wFormatTag: 3, nChannels: 1, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 4, nBlockAlign: 4, wBitsPerSample: 32, cbSize: 0 };
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 10_000_000, 0, &format, None).map_err(|_| NO_MIC)?;
        let capture: IAudioCaptureClient = client.GetService().map_err(|_| NO_MIC)?;
        client.Start().map_err(|_| NO_MIC)?;
        loop {
            std::thread::sleep(Duration::from_millis(20));
            let mut got = Vec::new();
            while capture.GetNextPacketSize().map_err(|_| NO_MIC)? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None).map_err(|_| NO_MIC)?;
                match flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 {
                    0 => got.extend_from_slice(std::slice::from_raw_parts(data as *const f32, frames as usize)),
                    _ => got.resize(got.len() + frames as usize, 0.0),
                }
                capture.ReleaseBuffer(frames).map_err(|_| NO_MIC)?;
            }
            if sound.send(Ok(got)).is_err() {
                _ = client.Stop();
                return Ok(());
            }
        }
    }
}

#[cfg(windows)]
fn transcribe(state: &mut whisper_rs::WhisperState, audio: &[f32], hint: &str, last: bool) -> String {
    let mut p = whisper_rs::FullParams::new(whisper_rs::SamplingStrategy::Greedy { best_of: 1 });
    p.set_language(Some("en"));
    p.set_n_threads(std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) as i32);
    p.set_no_context(true);
    p.set_single_segment(true);
    p.set_print_progress(false);
    p.set_print_timestamps(false);
    p.set_suppress_nst(true);
    if !last {
        p.set_temperature_inc(0.0);
    }
    let hint = hint.replace('\0', "");
    if !hint.is_empty() {
        p.set_initial_prompt(&hint);
    }
    let mut padded = audio.to_vec();
    padded.resize(audio.len().max(RATE * 11 / 10), 0.0);
    p.set_audio_ctx((padded.len() / FRAME + SLACK).min(1500) as i32);
    if state.full(p, &padded).is_err() {
        return String::new();
    }
    clean(&state.as_iter().filter_map(|s| s.to_str_lossy().ok().map(|t| t.into_owned())).collect::<String>())
}

pub struct Speech {
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
}

impl Speech {
    pub fn say(text: String) -> Self {
        let (stop, done) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (quit, over) = (stop.clone(), done.clone());
        std::thread::spawn(move || {
            #[cfg(windows)]
            if !cfg!(test) {
                speak(&text, &quit);
            }
            _ = (&text, &quit);
            over.store(true, Ordering::Relaxed);
        });
        Self { stop, done }
    }

    pub fn done(&self) -> bool {
        self.done.load(Ordering::Relaxed)
    }
}

impl Drop for Speech {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(windows)]
fn speak(text: &str, stop: &AtomicBool) {
    unsafe {
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Ok(voice) = CoCreateInstance::<_, ISpVoice>(&SpVoice, None, CLSCTX_ALL) {
            let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
            if voice.Speak(PCWSTR(wide.as_ptr()), (SPF_ASYNC.0 | SPF_IS_NOT_XML.0) as u32, None).is_ok() {
                let mut status = SPVOICESTATUS::default();
                while !stop.load(Ordering::Relaxed) && voice.GetStatus(&mut status, std::ptr::null_mut()).is_ok() && status.dwRunningState != SPRS_DONE.0 as u32 {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ = voice.Speak(PCWSTR::null(), SPF_PURGEBEFORESPEAK.0 as u32, None);
            }
        }
        CoUninitialize();
    }
}

pub fn prose(markdown: &str) -> String {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let (mut out, mut code) = (String::new(), false);
    for event in Parser::new_ext(markdown, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH) {
        match event {
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::End(TagEnd::CodeBlock) => code = false,
            Event::Text(t) | Event::Code(t) if !code => out.push_str(&t),
            Event::SoftBreak | Event::HardBreak => out.push(' '),
            Event::End(TagEnd::Paragraph | TagEnd::Item | TagEnd::Heading(_) | TagEnd::TableCell) => out.push('\n'),
            _ => {}
        }
    }
    out.trim().to_string()
}

#[derive(Default)]
struct Cut {
    rest: Vec<f32>,
    speech: Vec<f32>,
    voiced: usize,
    quiet: usize,
    floor: f32,
    level: f32,
    frames: usize,
    cuts: usize,
}

impl Cut {
    #[cfg_attr(unix, allow(dead_code))]
    fn push(&mut self, samples: &[f32]) -> Vec<Vec<f32>> {
        self.rest.extend_from_slice(samples);
        let mut done = Vec::new();
        while self.rest.len() >= FRAME {
            let frame: Vec<f32> = self.rest.drain(..FRAME).collect();
            let level = (frame.iter().map(|s| s * s).sum::<f32>() / FRAME as f32).sqrt();
            self.level = if self.level == 0.0 { level } else { self.level + (level - self.level) * 0.2 };
            self.frames += 1;
            if self.frames > SETTLE {
                self.floor = if self.level < self.floor || self.floor == 0.0 { self.level } else { self.floor + (self.level - self.floor) * 0.0005 };
            }
            let loud = (self.floor > 0.0 && level > (self.floor * 3.0).max(0.001)) || (self.cuts == 0 && level > CLEAR);
            self.speech.extend_from_slice(&frame);
            if loud {
                (self.voiced, self.quiet) = (self.voiced + 1, 0);
            } else if self.voiced > 0 {
                self.quiet += 1;
            }
            if self.voiced == 0 {
                let over = self.speech.len().saturating_sub(if self.cuts == 0 { FIRST_LEAD } else { LEAD } * FRAME);
                self.speech.drain(..over);
            } else if self.quiet >= PAUSE || self.speech.len() >= LONGEST {
                let said = std::mem::take(&mut self.speech);
                self.cuts += 1;
                if self.voiced >= SPOKEN {
                    done.push(said);
                }
                (self.voiced, self.quiet) = (0, 0);
            }
        }
        done
    }

    #[cfg_attr(unix, allow(dead_code))]
    fn live(&self) -> Option<&[f32]> {
        (self.voiced >= SPOKEN).then_some(&self.speech[..])
    }

    #[cfg_attr(unix, allow(dead_code))]
    fn flush(&mut self) -> Option<Vec<f32>> {
        let spoken = self.voiced >= SPOKEN;
        (self.voiced, self.quiet) = (0, 0);
        Some(std::mem::take(&mut self.speech)).filter(|_| spoken)
    }
}

#[cfg_attr(unix, allow(dead_code))]
fn clean(text: &str) -> String {
    let mut kept = String::new();
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '[' => depth += 1,
            ']' if depth > 0 => depth -= 1,
            _ if depth == 0 => kept.push(c),
            _ => {}
        }
    }
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let aside = (kept.starts_with('(') && kept.ends_with(')')) || (kept.len() > 1 && kept.starts_with('*') && kept.ends_with('*'));
    if aside { String::new() } else { kept }
}

pub fn context(typed: &str, recent: &[&str]) -> String {
    let mut words: Vec<&str> = Vec::new();
    let split = |t: &'static str| move |c: char| c.is_whitespace() || t.contains(c);
    for w in recent.iter().rev().flat_map(|t| t.split(split("`\"'()[]{},;<>*|"))) {
        let w = w.trim_end_matches(['.', ':', '!', '?']);
        let technical = (3..40).contains(&w.len()) && w.chars().any(|c| c.is_ascii_alphabetic()) && (w.contains(['.', '_', '/', '\\', ':']) || w.chars().skip(1).any(|c| c.is_ascii_uppercase()));
        if technical && !words.contains(&w) {
            words.push(w);
        }
        if words.len() == 24 {
            break;
        }
    }
    let typed: Vec<char> = typed.chars().collect();
    let typed: String = typed[typed.len().saturating_sub(200)..].iter().collect();
    format!("{} {}", words.join(", "), typed.trim()).trim().to_string()
}

pub fn spaced((before, after): (Option<char>, Option<char>), said: &str) -> String {
    let said = said.trim();
    if said.is_empty() {
        return String::new();
    }
    let word = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace());
    let lead = if word(before) && !said.starts_with(|c: char| ",.;:!?)".contains(c)) { " " } else { "" };
    let tail = if word(after) && !after.is_some_and(|c| ",.;:!?)".contains(c)) { " " } else { "" };
    format!("{lead}{said}{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heard_text_is_spaced_from_the_words_around_the_caret() {
        assert_eq!(spaced((None, None), " hello there "), "hello there");
        assert_eq!(spaced((Some('d'), None), "next"), " next");
        assert_eq!(spaced((Some(' '), None), "next"), "next");
        assert_eq!(spaced((Some('\n'), None), "next"), "next");
        assert_eq!(spaced((Some('d'), None), ", then"), ", then");
        assert_eq!(spaced((None, Some('f')), "please"), "please ");
        assert_eq!(spaced((Some('x'), Some('.')), "done"), " done");
        assert_eq!(spaced((Some('x'), Some('y')), " "), "");
    }

    #[test]
    fn speech_is_cut_into_utterances_at_pauses_and_clicks_are_dropped() {
        let tone = |secs: f32, amp: f32| (0..(secs * RATE as f32) as usize).map(|i| amp * (i as f32 * 0.07).sin()).collect::<Vec<f32>>();
        let hiss = |secs: f32| (0..(secs * RATE as f32) as usize).map(|i| 0.001 * ((i * 7919 % 13) as f32 / 6.0 - 1.0)).collect::<Vec<f32>>();
        let mut audio = hiss(1.0);
        audio.extend(tone(1.0, 0.2));
        audio.extend(hiss(1.0));
        audio.extend(tone(0.02, 0.5));
        audio.extend(hiss(1.0));
        audio.extend(tone(0.6, 0.2));
        audio.extend(hiss(0.4));
        let mut cut = Cut::default();
        let said: Vec<Vec<f32>> = audio.chunks(480).flat_map(|c| cut.push(c)).collect();
        assert_eq!(said.len(), 1, "one sentence, the click is too short and the last one has not paused yet");
        let secs = said[0].len() as f32 / RATE as f32;
        assert!((2.6..3.0).contains(&secs), "all that came before the first words, the speech and the pause: {secs}");
        assert_eq!(hiss(0.5).chunks(480).flat_map(|c| cut.push(c)).count(), 1, "the pause after the last one ends it");
    }

    #[test]
    fn speech_that_starts_with_the_microphone_is_heard_at_once_and_whole() {
        let tone = |secs: f32, amp: f32| (0..(secs * RATE as f32) as usize).map(|i| amp * (i as f32 * 0.07).sin()).collect::<Vec<f32>>();
        let mut cut = Cut::default();
        assert!(tone(0.2, 0.1).chunks(480).flat_map(|c| cut.push(c)).count() == 0 && cut.live().is_some());
        let mut rest = tone(1.0, 0.1);
        rest.extend(tone(1.0, 0.0004));
        let said: Vec<Vec<f32>> = rest.chunks(480).flat_map(|c| cut.push(c)).collect();
        assert!(said.len() == 1 && said[0].len() >= RATE * 19 / 10, "it ends at the pause and keeps its first words");
        let mut cut = Cut::default();
        tone(0.8, 0.01).chunks(480).for_each(|c| drop(cut.push(c)));
        let mut late = tone(0.3, 0.0004);
        late.extend(tone(0.4, 0.01));
        late.extend(tone(1.0, 0.0004));
        let said: Vec<Vec<f32>> = late.chunks(480).flat_map(|c| cut.push(c)).collect();
        assert!(said.len() == 1 && said[0].len() >= RATE * 22 / 10, "softer speech is known after its first gap, and still kept from the start");
    }

    #[test]
    fn a_quiet_microphone_is_still_heard() {
        let tone = |secs: f32, amp: f32| (0..(secs * RATE as f32) as usize).map(|i| amp * (i as f32 * 0.07).sin()).collect::<Vec<f32>>();
        let mut audio = tone(1.0, 0.0004);
        audio.extend(tone(1.0, 0.002));
        audio.extend(tone(1.0, 0.0004));
        let mut cut = Cut::default();
        assert_eq!(audio.chunks(480).flat_map(|c| cut.push(c)).count(), 1, "speech at -57 dBFS over a -70 dBFS room");
    }

    #[test]
    fn a_microphone_that_fades_in_still_ends_each_phrase() {
        let tone = |secs: f32, amp: f32| (0..(secs * RATE as f32) as usize).map(|i| amp * (i as f32 * 0.07).sin()).collect::<Vec<f32>>();
        let mut audio = vec![0.0; RATE * 3 / 10];
        audio.extend(tone(0.02, 0.00014));
        audio.extend(tone(1.5, 0.002));
        audio.extend(tone(1.0, 0.01));
        audio.extend(tone(1.5, 0.002));
        let mut cut = Cut::default();
        assert_eq!(audio.chunks(480).flat_map(|c| cut.push(c)).count(), 1, "a near-silent first frame must not pin the floor under the room noise");
    }

    #[test]
    fn the_phrase_being_spoken_is_shown_and_kept_on_stop() {
        let tone = |secs: f32, amp: f32| (0..(secs * RATE as f32) as usize).map(|i| amp * (i as f32 * 0.07).sin()).collect::<Vec<f32>>();
        let mut cut = Cut::default();
        assert!(cut.push(&tone(1.0, 0.001)).is_empty() && cut.live().is_none());
        assert!(cut.push(&tone(0.5, 0.2)).is_empty());
        assert!(cut.live().is_some_and(|s| s.len() > RATE / 2), "the phrase so far");
        assert!(cut.flush().is_some_and(|s| s.len() > RATE / 2));
        assert!(cut.live().is_none() && cut.flush().is_none(), "nothing is left after a flush");
    }

    #[test]
    fn a_reply_is_read_without_its_code() {
        let reply = "## Done\n\nI fixed `parse` in **main.rs**:\n\n```rust\nfn parse() {}\n```\n\n- run tests\n- push";
        assert_eq!(prose(reply), "Done\nI fixed parse in main.rs:\nrun tests\npush");
    }

    #[test]
    fn non_speech_marks_are_dropped() {
        assert_eq!(clean(" [BLANK_AUDIO]"), "");
        assert_eq!(clean(" (silence) "), "");
        assert_eq!(clean(" *sigh*"), "");
        assert_eq!(clean(" Run cargo test [MUSIC] now."), "Run cargo test now.");
        assert_eq!(clean(" Fix main.rs (the parser) please"), "Fix main.rs (the parser) please");
    }

    #[test]
    fn the_hint_keeps_technical_words_from_the_chat_and_the_typed_text() {
        let recent = ["I changed `src/agents/watch.rs` and parse_config.", "Run cargo test then check WatchEvent: done."];
        assert_eq!(context("fix the ", &recent), "WatchEvent, src/agents/watch.rs, parse_config fix the");
        assert_eq!(context("", &[]), "");
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "needs NOVA_WHISPER_MODELS (a folder of ggml models) and NOVA_WHISPER_WAVS (16 kHz mono 16-bit WAV files)"]
    fn whisper_transcribes_spoken_developer_phrases() {
        let wavs = std::fs::read_dir(std::env::var("NOVA_WHISPER_WAVS").unwrap()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect::<Vec<_>>();
        for model in std::fs::read_dir(std::env::var("NOVA_WHISPER_MODELS").unwrap()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "bin")) {
            whisper_rs::install_logging_hooks();
            let at = std::time::Instant::now();
            let whisper = whisper_rs::WhisperContext::new_with_params(&model, Default::default()).unwrap();
            let mut state = whisper.create_state().unwrap();
            eprintln!("loaded in {} ms", at.elapsed().as_millis());
            for wav in &wavs {
                let bytes = std::fs::read(wav).unwrap();
                let data = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
                let audio: Vec<f32> = bytes[data..].chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0).collect();
                for half in [1, 2, 3, 4, 6, 8, 10] {
                    let at = std::time::Instant::now();
                    let text = transcribe(&mut state, &audio[..audio.len().min(half * RATE / 2)], "src/agents/watch.rs, WatchEvent, cargo", half < 10);
                    eprintln!("{} ms of speech | {} ms | {text}", half * 500, at.elapsed().as_millis());
                }
                let mut cut = Cut::default();
                let mut said: Vec<Vec<f32>> = audio.chunks(480).flat_map(|c| cut.push(c)).collect();
                said.extend(cut.push(&vec![0.0; RATE]));
                for (hint, label) in [("", "no hint"), ("src/agents/watch.rs, WatchEvent, cargo", "hint")] {
                    let at = std::time::Instant::now();
                    let text: Vec<String> = said.iter().map(|s| transcribe(&mut state, s, hint, true)).collect();
                    eprintln!("{} | {} | {label} | {} ms | {} cuts | {}", model.file_name().unwrap().display(), wav.file_name().unwrap().display(), at.elapsed().as_millis(), said.len(), text.join(" / "));
                }
            }
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "needs NOVA_WHISPER_MODELS and NOVA_WHISPER_WAVS, and plays each file into dictation in real time"]
    fn words_show_soon_after_they_are_spoken() {
        let list = |var: &str, ext: &str| std::fs::read_dir(std::env::var(var).unwrap()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == ext)).collect::<Vec<_>>();
        for wav in list("NOVA_WHISPER_WAVS", "wav") {
            let bytes = std::fs::read(&wav).unwrap();
            let data = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
            let mut audio: Vec<f32> = bytes[data..].chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0).collect();
            audio.resize(audio.len() + RATE * 2, 0.0);
            let play = move |sound: &Sender<Result<Vec<f32>, String>>| {
                let start = std::time::Instant::now();
                for (i, c) in audio.chunks(FRAME).enumerate() {
                    std::thread::sleep(Duration::from_millis(20 * i as u64).saturating_sub(start.elapsed()));
                    let noisy = c.iter().enumerate().map(|(k, s)| s + ((i * FRAME + k) as f32 * 0.7).sin() * 0.0008).collect();
                    if sound.send(Ok(noisy)).is_err() {
                        return;
                    }
                }
            };
            let (tx, rx) = channel();
            let (at, name) = (std::time::Instant::now(), wav.file_name().unwrap().to_string_lossy().into_owned());
            let model = list("NOVA_WHISPER_MODELS", "bin").remove(0);
            std::thread::spawn(move || listen(&model, play, &AtomicBool::new(false), &AtomicBool::new(false), &Mutex::new("src/agents/watch.rs, WatchEvent, cargo".into()), &tx));
            while let Ok(h) = rx.recv() {
                match h {
                    Heard::Partial(t) => eprintln!("{name} | {} ms | {t}", at.elapsed().as_millis()),
                    Heard::Text(t) => {
                        eprintln!("{name} | {} ms | done: {t}", at.elapsed().as_millis());
                        break;
                    }
                    _ => {}
                }
            }
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "speaks aloud"]
    fn speech_is_heard_and_stops_at_once() {
        let stop = AtomicBool::new(false);
        let at = std::time::Instant::now();
        speak("Nova reads the reply aloud.", &stop);
        assert!(at.elapsed() > Duration::from_millis(800), "it waits for the voice to finish");
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let talking = std::thread::spawn(move || speak("This long sentence is cut off after half a second, so you hear only its first words and nothing more.", &quit));
        std::thread::sleep(Duration::from_millis(500));
        let at = std::time::Instant::now();
        stop.store(true, Ordering::Relaxed);
        talking.join().unwrap();
        assert!(at.elapsed() < Duration::from_millis(300), "stopped at once");
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "opens the microphone"]
    fn microphone_opens_and_stops() {
        let (sound, heard) = channel();
        let mic = std::thread::spawn(move || mic(&sound));
        let got: usize = (0..20).map(|_| heard.recv().unwrap().unwrap().len()).sum();
        drop(heard);
        mic.join().unwrap();
        assert!(got > RATE / 4, "about 400 ms of 16 kHz audio: {got}");
    }
}
