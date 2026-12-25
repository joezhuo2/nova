use super::*;
use crate::local::{self, Found, Server};

pub(super) const FIELD: usize = 100;
pub(super) const HEAD: &str = "Local models";
const ADD: &str = "Add a server by its address…";
const ADD_TIP: &str = "Any server that speaks the Anthropic Messages API: LM Studio, llama.cpp, vLLM, LiteLLM, or Ollama on another computer. For pictures and video: ComfyUI, or any server with /v1/images/generations";
const GHOST: &str = "localhost:1234   or   Name http://192.168.1.20:8000";

fn state(name: &str) -> String {
    match local::found(name) {
        Some(Found::Up(list)) => match list.len() + local::media().iter().filter(|m| m.0 == name).count() {
            1 => "1 model".into(),
            n => format!("{n} models"),
        },
        Some(Found::Down(why)) => why,
        None if crate::config::DEMO.load(std::sync::atomic::Ordering::Relaxed) => "Not running".into(),
        None => "Checking…".into(),
    }
}

pub(super) fn words(servers: &[Server], k: usize) -> String {
    match servers.get(k) {
        Some(s) => format!("{}\t{} local model server", s.name, s.url),
        None => format!("{ADD}\tlocal model server Ollama LM Studio llama.cpp vLLM LiteLLM ComfyUI image video"),
    }
}

impl Shell {
    fn servers_changed(&mut self) {
        local::set_servers(&self.config.servers);
        self.config.sync_local();
        self.config.save();
        set_models(self.config.picks());
        local::refresh();
    }

    pub(super) fn add_server(&mut self, typed: &str) {
        match local::typed(typed).and_then(|s| self.config.add_server(s)) {
            Ok(()) => self.servers_changed(),
            Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
        }
    }

    pub(super) fn local_row(&mut self, ui: &mut Ui, p: &mut Panel, k: usize, (i, label, r, shown, view): (usize, Rect, Rect, Rect, Rect), (focused, hit, picked): (bool, bool, bool)) {
        let (small, node) = (ui.px(12.0), ui.access.len());
        if ui.hovered(shown) || (p.adding == Some(FIELD) && k == local::all(&self.config.servers).len()) {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        let Some(s) = local::all(&self.config.servers).into_iter().nth(k) else {
            if p.adding == Some(FIELD) {
                connector_field(ui, p.input, (label, r, view), focused, GHOST, ("account-field", "Address of a local model server, Enter adds it, Esc cancels"));
                if ui.input.pressed && !ui.hovered(shown) {
                    p.adding = None;
                }
                return;
            }
            add_row(ui, ADD, "server-add", label, r, view);
            ui.hint(shown, ADD_TIP);
            ui.describe("server-add", Role::Button, ADD.trim_end_matches('…'), shown);
            if picked {
                (p.adding, self.row) = (Some(FIELD), Some(i));
                ui.set_input(p.input, "");
            }
            return;
        };
        let added = self.config.servers.iter().position(|o| *o == s);
        let asked = format!("server:{}", s.name);
        let confirm = self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS);
        let cross = Rect::new(label.x + label.w - ui.px(S24), r.y, ui.px(S24), r.h);
        let on_cross = added.is_some() && ui.hovered(cross);
        let said = ui.counted_text(&format!("server:{}", s.name), &state(&s.name));
        if confirm {
            row_name(ui, &format!("Click × again to remove {}", s.name), label, cross.x + ui.px(S12), RED, view);
        } else {
            let right = label.x + label.w - if added.is_some() { ui.px(S32) } else { 0.0 };
            let w = row_name(ui, &s.name, label, right, TEXT, view);
            let fitted = ui.fit(&said, small, Font::Text, (right - label.x - w - ui.px(S16)).max(0.0));
            let sw = ui.measure(&fitted, small, Font::Text);
            ui.text_in(&fitted, Rect { x: right - sw, ..label }, small, DIM, Font::Text, Some(view));
        }
        if added.is_some() {
            let w = ui.measure(CROSS, small, Font::Icon);
            ui.text_in(CROSS, Rect { x: cross.x + (cross.w - w) * 0.5, ..cross }, small, if confirm || on_cross { RED } else { DIM }, Font::Icon, Some(view));
        }
        let does = match added {
            _ if on_cross => "Remove this server, its models and its key".to_string(),
            Some(_) => format!("{}. Click to set or clear the key it asks for", s.url),
            None => format!("{}. Click to look again", s.url),
        };
        ui.hint(shown, &does);
        ui.describe(format!("server:{}", s.name), Role::Button, format!("{}, {said}. {does}", s.name), shown);
        ui.access[node].value = Some(said);
        match added {
            Some(at) if hit && on_cross && confirm => {
                local::forget_key(&s.name);
                self.config.servers.remove(at);
                self.removing = None;
                self.servers_changed();
            }
            Some(_) if hit && on_cross => self.removing = Some((asked, ui.time)),
            Some(_) if picked && self.repos.demo.is_none() => {
                let out = self.prompted.clone();
                std::thread::spawn(move || {
                    let asked = local::ask_key(&s.name);
                    local::refresh();
                    if let Err(e) = asked {
                        *out.lock().unwrap() = Some(Err(e));
                    }
                });
            }
            _ if picked => local::refresh(),
            _ => {}
        }
    }
}
