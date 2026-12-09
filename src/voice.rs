use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
#[cfg(windows)]
use windows::Win32::Media::Speech::*;
#[cfg(windows)]
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
#[cfg(windows)]
use windows::core::{IUnknown, Interface, PWSTR};

#[cfg(windows)]
const NO_ENGINE: &str = "Windows has no speech recognizer for dictation: add a language with speech recognition in Settings > Time & language > Language & region";
#[cfg(windows)]
const NO_MIC: &str = "Nova could not use a microphone: plug one in, and turn on Settings > Privacy & security > Microphone > Let desktop apps access your microphone";

pub enum Heard {
    #[cfg_attr(unix, allow(dead_code))]
    Text(String),
    Failed(String),
}

pub struct Dictation {
    stop: Arc<AtomicBool>,
    pub heard: Receiver<Heard>,
}

impl Dictation {
    pub fn start() -> Self {
        let (stop, (tx, heard)) = (Arc::new(AtomicBool::new(false)), channel());
        let quit = stop.clone();
        std::thread::spawn(move || {
            if let Err(e) = run(&quit, &tx) {
                _ = tx.send(Heard::Failed(e.into()));
            }
        });
        Self { stop, heard }
    }
}

#[cfg(test)]
impl Dictation {
    pub fn fake() -> (Sender<Heard>, Self) {
        let (tx, heard) = channel();
        (tx, Self { stop: Arc::default(), heard })
    }
}

impl Drop for Dictation {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(unix)]
fn run(_: &AtomicBool, _: &Sender<Heard>) -> Result<(), &'static str> {
    Err("Dictation uses Windows speech recognition, so it is not available on this system")
}

#[cfg(windows)]
fn run(stop: &AtomicBool, tx: &Sender<Heard>) -> Result<(), &'static str> {
    unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
    let ended = listen(stop, tx);
    unsafe { CoUninitialize() };
    ended
}

#[cfg(windows)]
fn listen(stop: &AtomicBool, tx: &Sender<Heard>) -> Result<(), &'static str> {
    unsafe {
        let recognizer: ISpRecognizer = CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_ALL).map_err(|_| NO_ENGINE)?;
        let audio: IUnknown = CoCreateInstance(&SpMMAudioIn, None, CLSCTX_ALL).map_err(|_| NO_MIC)?;
        recognizer.SetInput(&audio, true).map_err(|_| NO_MIC)?;
        let context = recognizer.CreateRecoContext().map_err(|_| NO_ENGINE)?;
        let flag = |e: SPEVENTENUM| 1u64 << e.0;
        let want = flag(SPEI_RECOGNITION) | flag(SPEI_END_SR_STREAM) | flag(SPEI_RESERVED1) | flag(SPEI_RESERVED2);
        context.SetInterest(want, want).map_err(|_| NO_ENGINE)?;
        context.SetNotifyWin32Event().map_err(|_| NO_ENGINE)?;
        let grammar = context.CreateGrammar(0).map_err(|_| NO_ENGINE)?;
        grammar.LoadDictation(None, SPLO_STATIC).map_err(|_| NO_ENGINE)?;
        grammar.SetDictationState(SPRS_ACTIVE).map_err(|_| NO_MIC)?;
        while !stop.load(Ordering::Relaxed) {
            _ = context.WaitForNotifyEvent(100);
            loop {
                let (mut event, mut got) = (SPEVENT::default(), 0);
                if context.GetEvents(1, &mut event, &mut got).is_err() || got == 0 {
                    break;
                }
                let held = (event._bitfield >> 16 == SPET_LPARAM_IS_OBJECT.0 && event.lParam.0 != 0).then(|| IUnknown::from_raw(event.lParam.0 as _));
                match SPEVENTENUM(event._bitfield & 0xffff) {
                    SPEI_RECOGNITION => {
                        let mut text = PWSTR::null();
                        if let Some(result) = held.and_then(|h| h.cast::<ISpRecoResult>().ok()).filter(|r| r.GetText(u32::MAX, u32::MAX, true, &mut text, None).is_ok()) {
                            let said = text.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(text.0 as _));
                            drop(result);
                            if !said.trim().is_empty() && tx.send(Heard::Text(said)).is_err() {
                                return Ok(());
                            }
                        }
                    }
                    SPEI_END_SR_STREAM if !stop.load(Ordering::Relaxed) => return Err(NO_MIC),
                    _ => {}
                }
            }
        }
        _ = grammar.SetDictationState(SPRS_INACTIVE);
        Ok(())
    }
}

pub fn spaced((before, after): (Option<char>, Option<char>), said: &str) -> String {
    let said = said.trim();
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
    }

    #[test]
    #[ignore = "opens the microphone"]
    fn recognizer_starts_and_stops() {
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let listening = std::thread::spawn(move || run(&quit, &channel().0));
        std::thread::sleep(std::time::Duration::from_secs(3));
        stop.store(true, Ordering::Relaxed);
        assert_eq!(listening.join().unwrap(), Ok(()));
    }
}
