use crate::agents::{AgentEvent, Source, Status, Step, Store, export, parse};
use crate::scene::{Scene, render::{FILM, Renderer}};
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

const FPS: usize = 30;
const PLAY: f64 = 12.5;
const REST: f64 = 2.5;
const GAP: f64 = 20.0;
const NEAR: f32 = 16.0;
const TURN: f32 = 1.2;

#[derive(Clone, Debug, PartialEq)]
enum Beat {
    Begin(String),
    Step(String),
    Context(u64),
    Rest,
}

fn beats(read: impl BufRead) -> Vec<(f64, Beat)> {
    let mut out: Vec<(f64, Beat)> = Vec::new();
    for l in read.lines().map_while(Result::ok).filter(|l| l.contains("\"timestamp\"")) {
        let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
        let Some(at) = v["timestamp"].as_str().and_then(parse::instant).map(|t| t as f64) else { continue };
        if v["type"] != "assistant" {
            continue;
        }
        let (m, u) = (&v["message"], &v["message"]["usage"]);
        if !matches!(out.first(), Some((_, Beat::Begin(_)))) {
            out.push((at, Beat::Begin(m["model"].as_str().unwrap_or_default().into())));
        }
        let tools = m["content"].as_array().into_iter().flatten().filter(|c| c["type"] == "tool_use");
        out.extend(tools.map(|c| (at, Beat::Step(c["name"].as_str().unwrap_or_default().into()))));
        let context = ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"].iter().filter_map(|k| u[*k].as_u64()).sum::<u64>();
        out.extend((context > 0).then_some((at, Beat::Context(context))));
    }
    out.extend(out.last().map(|l| (l.0, Beat::Rest)));
    out
}

fn squeeze(mut all: Vec<(f64, usize, Beat)>) -> Vec<(f64, usize, Beat)> {
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut last, mut sum) = (all.first().map_or(0.0, |b| b.0), 0.0);
    for b in &mut all {
        sum += (b.0 - last).clamp(0.0, GAP);
        last = b.0;
        b.0 = sum;
    }
    let scale = if sum > 0.0 { PLAY / sum } else { 0.0 };
    all.iter_mut().for_each(|b| b.0 *= scale);
    all
}

fn play(store: &mut Store, who: usize, beat: &Beat) {
    let id = if who == 0 { "clip".to_string() } else { format!("clip-{who}") };
    match beat {
        Beat::Begin(model) if who == 0 => {
            store.apply(&id, AgentEvent::Init { source: Source::Spawned, folder: PathBuf::from("clip"), model: model.clone(), mode: String::new() });
            store.apply(&id, AgentEvent::Status(Status::Working));
        }
        Beat::Begin(model) => {
            store.apply("clip", AgentEvent::Subagent { id: id.clone(), title: String::new(), model: Some(model.clone()) });
            store.apply(&id, AgentEvent::Status(Status::Working));
        }
        Beat::Step(tool) => store.apply(&id, AgentEvent::Step(Step { tool: tool.clone(), ..Step::default() })),
        Beat::Context(context) => store.apply(&id, AgentEvent::Message { id: String::new(), context: *context, output: 0 }),
        Beat::Rest => store.apply(&id, AgentEvent::Status(Status::Done)),
    }
}

fn read(source: &Path) -> Result<Vec<(f64, usize, Beat)>, String> {
    let open = |p: &Path| std::fs::File::open(p).map(|f| beats(BufReader::new(f)));
    let mut files = vec![open(source).map_err(|e| e.to_string())?];
    let subs = std::fs::read_dir(source.with_extension("").join("subagents")).into_iter().flatten().flatten().map(|e| e.path());
    files.extend(subs.filter(|p| p.extension().is_some_and(|e| e == "jsonl")).filter_map(|p| open(&p).ok()));
    if files[0].is_empty() {
        return Err("this session has no replies yet".into());
    }
    let start = files[0][0].0;
    Ok(squeeze(files.into_iter().enumerate().flat_map(|(k, f)| f.into_iter().map(move |(at, b)| (at.max(start), k, b))).collect()))
}

pub fn save(home: &Path, roots: &[PathBuf], id: &str, title: &str) -> Result<PathBuf, String> {
    let source = roots.iter().find_map(|r| export::find_in(r, id)).ok_or("no transcript for this session yet")?;
    let all = read(&source)?;
    crate::platform::low_priority(false);
    let (mut store, mut scene, mut ui) = (Store::default(), Scene::new(0, false), crate::ui::Ui::new());
    scene.camera.look(glam::Vec3::ZERO, NEAR, true);
    let mut renderer = pollster::block_on(Renderer::offscreen(&scene))?;
    let (to, frames) = (|kind: &str| export::place(home, id, title, kind), ((PLAY + REST) * FPS as f64) as usize);
    let mut draw = |film: &mut dyn FnMut(usize, Vec<u8>) -> Result<(), String>| {
        let mut next = 0;
        for n in 0..frames {
            while next < all.len() && all[next].0 <= n as f64 / FPS as f64 {
                play(&mut store, all[next].1, &all[next].2);
                next += 1;
            }
            scene.sync(&store);
            scene.camera.orbit(TURN, 0.0);
            scene.update(1.0 / FPS as f32, None);
            film(n, renderer.shot(&scene, &mut ui)?)?;
        }
        Ok::<(), String>(())
    };
    #[cfg(windows)]
    if let Ok(film) = mp4::Film::new(&to("mp4")) {
        draw(&mut |n, pixels| film.add(n, &pixels))?;
        film.end()?;
        return Ok(to("mp4"));
    }
    let path = to("gif");
    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut gif = image::codecs::gif::GifEncoder::new_with_speed(std::io::BufWriter::new(file), 20);
    gif.set_repeat(image::codecs::gif::Repeat::Infinite).map_err(|e| e.to_string())?;
    draw(&mut |n, mut pixels| {
        if n % 3 > 0 {
            return Ok(());
        }
        pixels.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
        let whole = image::RgbaImage::from_raw(FILM.0, FILM.1, pixels).ok_or("a frame came back short")?;
        let small = image::imageops::thumbnail(&whole, FILM.0 / 2, FILM.1 / 2);
        gif.encode_frame(image::Frame::from_parts(small, 0, 0, image::Delay::from_numer_denom_ms(100, 1))).map_err(|e| e.to_string())
    })?;
    Ok(path)
}

#[cfg(windows)]
mod mp4 {
    use super::{FILM, FPS};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::{PCWSTR, Result};

    const BITS: u32 = 8_000_000;

    pub struct Film(IMFSinkWriter, u32);

    fn kind(format: &windows::core::GUID) -> Result<IMFMediaType> {
        unsafe {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, format)?;
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, u64::from(FILM.0) << 32 | u64::from(FILM.1))?;
            t.SetUINT64(&MF_MT_FRAME_RATE, (FPS as u64) << 32 | 1)?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
            Ok(t)
        }
    }

    impl Film {
        pub fn new(to: &Path) -> Result<Self> {
            let name: Vec<u16> = to.as_os_str().encode_wide().chain([0]).collect();
            unsafe {
                _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
                let writer = MFCreateSinkWriterFromURL(PCWSTR(name.as_ptr()), None, None)?;
                let out = kind(&MFVideoFormat_H264)?;
                out.SetUINT32(&MF_MT_AVG_BITRATE, BITS)?;
                let stream = writer.AddStream(&out)?;
                let from = kind(&MFVideoFormat_RGB32)?;
                from.SetUINT32(&MF_MT_DEFAULT_STRIDE, FILM.0 * 4)?;
                writer.SetInputMediaType(stream, &from, None)?;
                writer.BeginWriting()?;
                Ok(Film(writer, stream))
            }
        }

        fn write(&self, n: usize, pixels: &[u8]) -> Result<()> {
            let each = 10_000_000 / FPS as i64;
            unsafe {
                let buffer = MFCreateMemoryBuffer(pixels.len() as u32)?;
                let mut at = std::ptr::null_mut();
                buffer.Lock(&mut at, None, None)?;
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), at, pixels.len());
                buffer.Unlock()?;
                buffer.SetCurrentLength(pixels.len() as u32)?;
                let sample = MFCreateSample()?;
                sample.AddBuffer(&buffer)?;
                sample.SetSampleTime(n as i64 * each)?;
                sample.SetSampleDuration(each)?;
                self.0.WriteSample(self.1, &sample)
            }
        }

        pub fn add(&self, n: usize, pixels: &[u8]) -> std::result::Result<(), String> {
            self.write(n, pixels).map_err(|e| e.message())
        }

        pub fn end(self) -> std::result::Result<(), String> {
            unsafe { self.0.Finalize() }.map_err(|e| e.message())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_s_steps_are_squeezed_into_the_clip_with_the_waiting_cut() {
        let line = |at: &str, tool: &str| format!("{{\"type\":\"assistant\",\"timestamp\":\"2026-12-01T{at}Z\",\"message\":{{\"model\":\"claude-opus-5-6\",\"usage\":{{\"input_tokens\":5,\"cache_read_input_tokens\":100}},\"content\":[{{\"type\":\"tool_use\",\"name\":\"{tool}\"}}]}}}}");
        let text = [line("10:00:00", "Read"), "{\"type\":\"user\",\"timestamp\":\"2026-12-01T10:00:05Z\"}".into(), line("10:00:10", "Edit"), line("15:00:00", "Bash")].join("\n");
        let all = squeeze(beats(text.as_bytes()).into_iter().map(|(t, b)| (t, 0, b)).collect());
        let steps: Vec<(f64, &str)> = all.iter().filter_map(|b| if let Beat::Step(t) = &b.2 { Some(((b.0 * 100.0).round() / 100.0, t.as_str())) } else { None }).collect();
        assert_eq!(steps, [(0.0, "Read"), (4.17, "Edit"), (12.5, "Bash")], "five hours of waiting count as twenty seconds");
        let mut store = Store::default();
        all.iter().for_each(|b| play(&mut store, b.1, &b.2));
        play(&mut store, 1, &Beat::Begin("claude-haiku-5-5".into()));
        let a = store.get("clip").unwrap();
        assert_eq!((a.steps_total, a.status, store.agents.len()), (3, Status::Done, 2));
        assert!(beats("".as_bytes()).is_empty());
    }
}
