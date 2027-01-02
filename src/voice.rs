use crate::util::lock;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::time::Duration;
#[cfg(windows)]
use windows::Win32::Media::{Audio::*, DxMediaObjects::*, Speech::*};
#[cfg(windows)]
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, STGM_READ};
#[cfg(windows)]
use windows::core::{HSTRING, PCWSTR};

#[cfg(windows)]
const NO_MIC: &str = "Nova could not use a microphone: plug one in, and turn on Settings > Privacy & security > Microphone > Let desktop apps access your microphone";
#[cfg(windows)]
const LOST_MIC: &str = "The microphone picked in Settings > General is not connected, so Nova listens to the system default";
#[cfg(windows)]
const ONECORE: PCWSTR = windows::core::w!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices");
#[cfg(windows)]
const DEVICE_NAME: windows::Win32::Foundation::PROPERTYKEY = windows::Win32::Foundation::PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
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
const BEHIND: usize = 240;
const AHEAD: usize = 60;
const FILLER: [&str; 21] = ["um", "uh", "hmm", "hm", "mm", "mhm", "ah", "oh", "so", "you", "the", "a", "yeah", "okay", "ok", "right", "thank", "thanks", "for", "watching", "bye"];
const STOPS: [&str; 17] = ["stop", "stop it", "stop that", "stop now", "stop talking", "stop reading", "wait", "wait a second", "hold on", "quiet", "be quiet", "shut up", "enough", "thats enough", "pause", "cancel", "never mind"];

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub mic: String,
    pub voice: String,
    pub rate: i32,
    pub volume: u32,
    pub pause: u32,
}

impl Default for Setup {
    fn default() -> Self {
        Self { mic: String::new(), voice: String::new(), rate: 0, volume: 100, pause: 800 }
    }
}

impl Setup {
    pub fn clamped(self) -> Self {
        Self { rate: self.rate.clamp(-10, 10), volume: self.volume.clamp(10, 100), pause: self.pause.clamp(500, 3000), ..self }
    }
}

#[cfg_attr(unix, allow(dead_code))]
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub mics: Vec<(String, String)>,
    pub voices: Vec<(String, String)>,
}

static FOUND: Mutex<Option<Found>> = Mutex::new(None);

pub fn look() {
    #[cfg(windows)]
    if !cfg!(test) {
        std::thread::spawn(|| {
            let found = list();
            *lock(&FOUND) = Some(found);
        });
    }
}

#[cfg_attr(unix, allow(dead_code))]
pub fn found() -> Option<Found> {
    lock(&FOUND).clone()
}

#[cfg(windows)]
fn list() -> Found {
    unsafe {
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let found = Found { mics: mics().unwrap_or_default(), voices: [SPCAT_VOICES, ONECORE].into_iter().flat_map(|c| voices(c).unwrap_or_default()).fold(Vec::new(), |mut all, v| {
            if !all.iter().any(|a: &(String, String)| a.0 == v.0) {
                all.push(v);
            }
            all
        }) };
        CoUninitialize();
        found
    }
}

#[cfg(windows)]
unsafe fn owned(text: windows::core::PWSTR) -> String {
    unsafe {
        let said = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as *const _));
        said
    }
}

#[cfg(windows)]
unsafe fn mics() -> windows::core::Result<Vec<(String, String)>> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let named = |i: u32| {
            let d = all.Item(i)?;
            windows::core::Result::Ok((d.OpenPropertyStore(STGM_READ)?.GetValue(&DEVICE_NAME)?.to_string(), owned(d.GetId()?)))
        };
        Ok((0..all.GetCount()?).filter_map(|i| named(i).ok()).collect())
    }
}

#[cfg(windows)]
unsafe fn voices(category: PCWSTR) -> windows::core::Result<Vec<(String, String)>> {
    unsafe {
        let group: ISpObjectTokenCategory = CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)?;
        group.SetId(category, false)?;
        let (tokens, mut all) = (group.EnumTokens(PCWSTR::null(), PCWSTR::null())?, Vec::new());
        loop {
            let mut token = None;
            _ = tokens.Next(1, &mut token, None);
            let Some(token) = token else { return Ok(all) };
            if let (Ok(name), Ok(id)) = (token.GetStringValue(PCWSTR::null()), token.GetId()) {
                all.push((owned(name).replace(" Desktop", ""), owned(id)));
            }
        }
    }
}

pub enum Heard {
    #[cfg_attr(unix, allow(dead_code))]
    Text(String),
    #[cfg_attr(unix, allow(dead_code))]
    Partial(String),
    #[cfg_attr(unix, allow(dead_code))]
    Note(String),
    Failed(String),
}

type Held = Box<dyn Fn() -> bool + Send>;

#[cfg_attr(unix, allow(dead_code))]
enum Ear {
    Dictate,
    Talk,
    Hold(Held),
}

pub struct Dictation {
    stop: Arc<AtomicBool>,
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
    pub fn start(hint: String, setup: Setup) -> Self {
        Self::open(hint, setup, Ear::Dictate)
    }

    pub fn talk(hint: String, setup: Setup) -> Self {
        Self::open(hint, setup, Ear::Talk)
    }

    #[cfg(windows)]
    pub fn hold(hint: String, setup: Setup, held: impl Fn() -> bool + Send + 'static) -> Self {
        Self::open(hint, setup, Ear::Hold(Box::new(held)))
    }

    fn open(hint: String, setup: Setup, ear: Ear) -> Self {
        let (stop, hint, (tx, heard)) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(hint)), channel());
        let (quit, said) = (stop.clone(), hint.clone());
        std::thread::spawn(move || {
            if let Err(e) = run(&quit, &said, &setup, &tx, ear) {
                _ = tx.send(Heard::Failed(e));
            }
        });
        Self { stop, hint, heard, live: None, ended: false }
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

    #[cfg(windows)]
    pub fn wait(&self) -> Option<Heard> {
        self.heard.recv().ok()
    }

    pub fn hint(&self, hint: String) {
        *lock(&self.hint) = hint;
    }
}

#[cfg(test)]
impl Dictation {
    pub fn fake() -> (Sender<Heard>, Self) {
        let (tx, heard) = channel();
        (tx, Self { stop: Arc::default(), hint: Arc::default(), heard, live: None, ended: false })
    }
}

impl Drop for Dictation {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(unix)]
fn run(_: &AtomicBool, _: &Mutex<String>, _: &Setup, _: &Sender<Heard>, _: Ear) -> Result<(), String> {
    Err("Dictation runs on Windows only, so it is not available on this system".into())
}

#[cfg(windows)]
fn run(stop: &AtomicBool, hint: &Mutex<String>, setup: &Setup, tx: &Sender<Heard>, ear: Ear) -> Result<(), String> {
    let (id, told, talk) = (setup.mic.clone(), tx.clone(), matches!(ear, Ear::Talk));
    let held = if let Ear::Hold(held) = ear { Some(held) } else { None };
    listen(&model(tx)?, move |sound| mic(sound, &id, &told, talk), stop, hint, setup.pause, held, tx)
}

#[cfg(windows)]
fn listen(model: &std::path::Path, mic: impl FnOnce(&Sender<Result<Vec<f32>, String>>) + Send + 'static, stop: &AtomicBool, hint: &Mutex<String>, pause: u32, held: Option<Held>, tx: &Sender<Heard>) -> Result<(), String> {
    whisper_rs::install_logging_hooks();
    let (sound, heard) = channel();
    std::thread::spawn(move || mic(&sound));
    let broken = |_| format!("Nova could not load the speech model {}: delete it to download it again", model.display());
    let whisper = whisper_rs::WhisperContext::new_with_params(model, Default::default()).map_err(broken)?;
    let mut state = whisper.create_state().map_err(broken)?;
    if let Some(held) = held {
        let mut all = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            match heard.recv_timeout(Duration::from_millis(50)) {
                Ok(got) => all.extend(got?),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return Err(NO_MIC.into()),
            }
            if !held() || all.len() >= LONGEST {
                all.extend(heard.try_iter().flatten().flatten());
                all.truncate(LONGEST);
                let mut cut = Cut::new(pause);
                let spoke = !cut.push(&all).is_empty() || cut.flush().is_some();
                _ = tx.send(Heard::Text(if spoke { transcribe(&mut state, &all, &lock(hint).clone(), true) } else { String::new() }));
                return Ok(());
            }
        }
        return Ok(());
    }
    let (mut cut, mut shown) = (Cut::new(pause), 0);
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
        let mut said = cut.push(&samples);
        said.extend(quit.then(|| cut.flush()).flatten());
        let hint = lock(hint).clone();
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
    let _one = lock(&FETCH);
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
fn mic(sound: &Sender<Result<Vec<f32>, String>>, id: &str, told: &Sender<Heard>, talk: bool) {
    unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
    if !(talk && uncoupled(sound, id).is_ok()) && let Err(e) = capture(sound, id, told) {
        _ = sound.send(Err(e.into()));
    }
    unsafe { CoUninitialize() };
}

#[cfg(windows)]
#[windows_core::implement(IMediaBuffer)]
struct Heap {
    bytes: std::cell::UnsafeCell<Vec<u8>>,
    len: std::cell::Cell<u32>,
}

#[cfg(windows)]
impl IMediaBuffer_Impl for Heap_Impl {
    fn SetLength(&self, len: u32) -> windows::core::Result<()> {
        self.len.set(len.min(unsafe { (*self.bytes.get()).len() } as u32));
        Ok(())
    }

    fn GetMaxLength(&self) -> windows::core::Result<u32> {
        Ok(unsafe { (*self.bytes.get()).len() } as u32)
    }

    fn GetBufferAndLength(&self, data: *mut *mut u8, len: *mut u32) -> windows::core::Result<()> {
        unsafe {
            if !data.is_null() {
                *data = (*self.bytes.get()).as_mut_ptr();
            }
            if !len.is_null() {
                *len = self.len.get();
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
fn uncoupled(sound: &Sender<Result<Vec<f32>, String>>, id: &str) -> windows::core::Result<()> {
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::MediaFoundation::{CWMAudioAEC, FORMAT_WaveFormatEx, MEDIASUBTYPE_PCM, MEDIATYPE_Audio, SINGLE_CHANNEL_AEC};
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::core::Interface;
    const AEC: windows::core::GUID = windows::core::GUID::from_u128(0x6f52c567_0360_4bd2_9617_ccbf1421c939);
    const MODE: PROPERTYKEY = PROPERTYKEY { fmtid: AEC, pid: 2 };
    const DEVICES: PROPERTYKEY = PROPERTYKEY { fmtid: AEC, pid: 4 };
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let mics = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let named = |i: u32| mics.Item(i).and_then(|d| d.GetId()).is_ok_and(|p| {
            let same = p.to_string().is_ok_and(|p| p == id);
            CoTaskMemFree(Some(p.0 as _));
            same
        });
        let at = (!id.is_empty()).then(|| (0..mics.GetCount().unwrap_or(0)).find(|i| named(*i))).flatten();
        let dmo: IMediaObject = CoCreateInstance(&CWMAudioAEC, None, CLSCTX_ALL)?;
        let store: IPropertyStore = dmo.cast()?;
        store.SetValue(&MODE, &PROPVARIANT::from(SINGLE_CHANNEL_AEC.0))?;
        if let Some(at) = at {
            store.SetValue(&DEVICES, &PROPVARIANT::from((0xffff_0000 | at) as i32))?;
        }
        let mut wave = WAVEFORMATEX { wFormatTag: 1, nChannels: 1, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
        let kind = DMO_MEDIA_TYPE { majortype: MEDIATYPE_Audio, subtype: MEDIASUBTYPE_PCM, bFixedSizeSamples: true.into(), lSampleSize: 2, formattype: FORMAT_WaveFormatEx, cbFormat: size_of::<WAVEFORMATEX>() as u32, pbFormat: &raw mut wave as _, ..Default::default() };
        dmo.SetOutputType(0, Some(&kind), 0)?;
        dmo.AllocateStreamingResources()?;
        let heap: windows::core::ComObject<Heap> = Heap { bytes: vec![0; RATE * 2].into(), len: 0.into() }.into();
        let (began, mut any) = (std::time::Instant::now(), false);
        loop {
            std::thread::sleep(Duration::from_millis(20));
            let mut got: Vec<f32> = Vec::new();
            loop {
                heap.len.set(0);
                let mut out = [DMO_OUTPUT_DATA_BUFFER { pBuffer: std::mem::ManuallyDrop::new(Some(heap.to_interface())), ..Default::default() }];
                let mut status = 0;
                let did = dmo.ProcessOutput(0, &mut out, &mut status);
                drop(std::mem::ManuallyDrop::take(&mut out[0].pBuffer));
                did?;
                let bytes = &(&*heap.bytes.get())[..heap.len.get() as usize];
                got.extend(bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0));
                if out[0].dwStatus & DMO_OUTPUT_DATA_BUFFERF_INCOMPLETE.0 as u32 == 0 {
                    break;
                }
            }
            any |= !got.is_empty();
            if !any && began.elapsed() > Duration::from_secs(2) {
                return Err(windows::Win32::Foundation::E_FAIL.into());
            }
            if sound.send(Ok(got)).is_err() {
                _ = dmo.FreeStreamingResources();
                return Ok(());
            }
        }
    }
}

#[cfg(windows)]
fn capture(sound: &Sender<Result<Vec<f32>, String>>, id: &str, told: &Sender<Heard>) -> Result<(), &'static str> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|_| NO_MIC)?;
        let picked = devices.GetDevice(&HSTRING::from(id)).ok().filter(|d| !id.is_empty() && d.GetState().is_ok_and(|s| s == DEVICE_STATE_ACTIVE));
        if picked.is_none() && !id.is_empty() {
            _ = told.send(Heard::Note(LOST_MIC.into()));
        }
        let client: IAudioClient = picked.map_or_else(|| devices.GetDefaultAudioEndpoint(eCapture, eConsole), Ok).and_then(|d| d.Activate(CLSCTX_ALL, None)).map_err(|_| NO_MIC)?;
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
    at: Arc<AtomicUsize>,
    text: Arc<str>,
}

impl Speech {
    pub fn say(text: String, setup: Setup) -> Self {
        let (stop, done, at, text) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)), Arc::<str>::from(text));
        let (quit, over, place, words) = (stop.clone(), done.clone(), at.clone(), text.clone());
        std::thread::spawn(move || {
            #[cfg(windows)]
            if !cfg!(test) {
                speak(&words, &setup, &quit, &place);
            }
            _ = (&words, &setup, &quit, &place);
            over.store(true, Ordering::Relaxed);
        });
        Self { stop, done, at, text }
    }

    pub fn near(&self) -> String {
        let units: Vec<u16> = self.text.encode_utf16().collect();
        let at = self.at.load(Ordering::Relaxed).min(units.len());
        String::from_utf16_lossy(&units[at.saturating_sub(BEHIND)..(at + AHEAD).min(units.len())])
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
fn speak(text: &str, setup: &Setup, stop: &AtomicBool, at: &AtomicUsize) -> bool {
    let mut picked = setup.voice.is_empty();
    unsafe {
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Ok(voice) = CoCreateInstance::<_, ISpVoice>(&SpVoice, None, CLSCTX_ALL) {
            if !setup.voice.is_empty() && let Ok(token) = CoCreateInstance::<_, ISpObjectToken>(&SpObjectToken, None, CLSCTX_ALL) {
                picked = token.SetId(PCWSTR::null(), &HSTRING::from(setup.voice.as_str()), false).and_then(|_| voice.SetVoice(&token)).is_ok();
            }
            _ = voice.SetRate(setup.rate);
            _ = voice.SetVolume(setup.volume as u16);
            let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
            if voice.Speak(PCWSTR(wide.as_ptr()), (SPF_ASYNC.0 | SPF_IS_NOT_XML.0) as u32, None).is_ok() {
                let mut status = SPVOICESTATUS::default();
                while !stop.load(Ordering::Relaxed) && voice.GetStatus(&mut status, std::ptr::null_mut()).is_ok() && status.dwRunningState != SPRS_DONE.0 as u32 {
                    at.store(status.ulInputWordPos as usize, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ = voice.Speak(PCWSTR::null(), SPF_PURGEBEFORESPEAK.0 as u32, None);
            }
        }
        CoUninitialize();
    }
    picked
}

fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase().replace(['\'', '’'], "");
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

pub fn stops(heard: &str) -> bool {
    let mut said = words(heard);
    said.retain(|w| !matches!(w.as_str(), "please" | "nova" | "claude" | "no" | "hey" | "okay" | "ok"));
    said.dedup();
    STOPS.contains(&said.join(" ").as_str())
}

pub fn meant(heard: &str) -> bool {
    words(heard).iter().any(|w| !FILLER.contains(&w.as_str()))
}

pub fn echo(heard: &str, near: &str) -> bool {
    let (heard, near) = (words(heard), words(near));
    match heard.len() {
        0 => true,
        1 => near.contains(&heard[0]),
        n => heard.windows(2).filter(|h| near.windows(2).any(|w| w == *h)).count() * 5 >= (n - 1) * 2,
    }
}

pub fn breaks_in(heard: &str, near: &str, whole: bool) -> bool {
    meant(heard) && !echo(heard, near) && (whole || stops(heard) || words(heard).len() > 1)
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
    pause: usize,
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
    fn new(pause: u32) -> Self {
        Self { pause: pause as usize * RATE / 1000 / FRAME, ..Self::default() }
    }

    fn spoken(&self) -> usize {
        self.speech.len() - self.quiet.saturating_sub(PAUSE) * FRAME
    }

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
            } else if self.quiet >= self.pause || self.speech.len() >= LONGEST {
                self.speech.truncate(self.spoken());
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
        (self.voiced >= SPOKEN).then(|| &self.speech[..self.spoken()])
    }

    #[cfg_attr(unix, allow(dead_code))]
    fn flush(&mut self) -> Option<Vec<f32>> {
        let spoken = self.voiced >= SPOKEN;
        self.speech.truncate(self.spoken());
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
    fn your_words_break_into_a_reply_and_its_own_echo_does_not() {
        let near = "All 42 tests pass. I also stopped the old server and moved the config file into the docs folder.";
        for heard in ["tests pass I also stopped", "the old server", "moved the config file in to the docs", "Um, yeah.", "Thank you.", "", "Thanks for watching!"] {
            assert!(!breaks_in(heard, near, true), "{heard}");
        }
        for heard in ["Stop.", "wait, which folder", "No, put it back", "run the linter too"] {
            assert!(breaks_in(heard, near, false) && breaks_in(heard, near, true), "{heard}");
        }
        assert!(!breaks_in("Yes.", near, false) && breaks_in("Yes.", near, true), "one word counts once the phrase has ended");
        assert!(["Stop, please.", "Okay, stop stop.", "That's enough", "Nova, hold on!", "never mind"].iter().all(|s| stops(s)));
        assert!(!["stop using tabs", "don't stop", "wait for the build", ""].iter().any(|s| stops(s)));
    }

    #[test]
    fn only_what_was_read_lately_counts_as_an_echo() {
        let speech = Speech::say(format!("stop {} here", "word ".repeat(200)), Setup::default());
        assert!(speech.near().starts_with("stop"));
        speech.at.store(900, Ordering::Relaxed);
        assert!(!speech.near().contains("stop") && speech.near().len() == BEHIND + AHEAD);
    }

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
        let mut cut = Cut::new(800);
        let said: Vec<Vec<f32>> = audio.chunks(480).flat_map(|c| cut.push(c)).collect();
        assert_eq!(said.len(), 1, "one sentence, the click is too short and the last one has not paused yet");
        let secs = said[0].len() as f32 / RATE as f32;
        assert!((2.6..3.0).contains(&secs), "all that came before the first words, the speech and the pause: {secs}");
        assert_eq!(hiss(0.5).chunks(480).flat_map(|c| cut.push(c)).count(), 1, "the pause after the last one ends it");
    }

    #[test]
    fn speech_that_starts_with_the_microphone_is_heard_at_once_and_whole() {
        let tone = |secs: f32, amp: f32| (0..(secs * RATE as f32) as usize).map(|i| amp * (i as f32 * 0.07).sin()).collect::<Vec<f32>>();
        let mut cut = Cut::new(800);
        assert!(tone(0.2, 0.1).chunks(480).flat_map(|c| cut.push(c)).count() == 0 && cut.live().is_some());
        let mut rest = tone(1.0, 0.1);
        rest.extend(tone(1.0, 0.0004));
        let said: Vec<Vec<f32>> = rest.chunks(480).flat_map(|c| cut.push(c)).collect();
        assert!(said.len() == 1 && said[0].len() >= RATE * 19 / 10, "it ends at the pause and keeps its first words");
        let mut cut = Cut::new(800);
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
        let mut cut = Cut::new(800);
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
        let mut cut = Cut::new(800);
        assert_eq!(audio.chunks(480).flat_map(|c| cut.push(c)).count(), 1, "a near-silent first frame must not pin the floor under the room noise");
    }

    #[test]
    fn the_phrase_being_spoken_is_shown_and_kept_on_stop() {
        let tone = |secs: f32, amp: f32| (0..(secs * RATE as f32) as usize).map(|i| amp * (i as f32 * 0.07).sin()).collect::<Vec<f32>>();
        let mut cut = Cut::new(800);
        assert!(cut.push(&tone(1.0, 0.001)).is_empty() && cut.live().is_none());
        assert!(cut.push(&tone(0.5, 0.2)).is_empty());
        assert!(cut.live().is_some_and(|s| s.len() > RATE / 2), "the phrase so far");
        assert!(cut.flush().is_some_and(|s| s.len() > RATE / 2));
        assert!(cut.live().is_none() && cut.flush().is_none(), "nothing is left after a flush");
    }

    #[test]
    fn a_longer_pause_keeps_a_phrase_open_and_leaves_its_silence_out() {
        let tone = |secs: f32, amp: f32| (0..(secs * RATE as f32) as usize).map(|i| amp * (i as f32 * 0.07).sin()).collect::<Vec<f32>>();
        let audio = [tone(1.0, 0.0004), tone(1.0, 0.1), tone(1.2, 0.0004), tone(1.0, 0.1), tone(2.2, 0.0004)].concat();
        let said = |pause: u32| {
            let mut cut = Cut::new(pause);
            audio.chunks(480).flat_map(|c| cut.push(c)).map(|s| s.len() as f32 / RATE as f32).collect::<Vec<f32>>()
        };
        assert_eq!((said(500).len(), said(800).len(), said(2000).len(), said(3000).len()), (2, 2, 1, 0), "a phrase ends only after the chosen silence");
        assert!((4.8..5.1).contains(&said(2000)[0]), "the two seconds of silence are not sent on: {:?}", said(2000));
        let mut cut = Cut::new(3000);
        audio.chunks(480).for_each(|c| drop(cut.push(c)));
        assert!(cut.live().is_some_and(|s| s.len() < RATE * 51 / 10) && cut.flush().is_some_and(|s| s.len() < RATE * 51 / 10));
    }

    #[test]
    fn settings_read_from_a_file_stay_within_what_windows_takes() {
        let kept = Setup { rate: 40, volume: 900, pause: 0, ..Setup::default() }.clamped();
        assert_eq!((kept.rate, kept.volume, kept.pause), (10, 100, 500));
        assert_eq!(Setup::default().clamped(), Setup::default());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "asks Windows for its microphones and voices, and speaks at volume 0"]
    fn windows_lists_its_microphones_and_each_voice_speaks() {
        let found = list();
        eprintln!("{found:#?}");
        assert!(!found.voices.is_empty());
        for (name, id) in found.voices {
            let at = std::time::Instant::now();
            assert!(speak("One two three.", &Setup { voice: id, volume: 0, ..Setup::default() }, &AtomicBool::new(false), &AtomicUsize::new(0)), "{name}");
            assert!(at.elapsed() > Duration::from_millis(500), "{name} said nothing");
        }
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
                let mut cut = Cut::new(800);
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
            std::thread::spawn(move || listen(&model, play, &AtomicBool::new(false), &Mutex::new("src/agents/watch.rs, WatchEvent, cargo".into()), 800, None, &tx));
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
        speak("Nova reads the reply aloud.", &Setup::default(), &stop, &AtomicUsize::new(0));
        assert!(at.elapsed() > Duration::from_millis(800), "it waits for the voice to finish");
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let talking = std::thread::spawn(move || speak("This long sentence is cut off after half a second, so you hear only its first words and nothing more.", &Setup::default(), &quit, &AtomicUsize::new(0)));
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
        let mic = std::thread::spawn(move || mic(&sound, "", &channel().0, false));
        let got: usize = (0..20).map(|_| heard.recv().unwrap().unwrap().len()).sum();
        drop(heard);
        mic.join().unwrap();
        assert!(got > RATE / 4, "about 400 ms of 16 kHz audio: {got}");
    }
}
