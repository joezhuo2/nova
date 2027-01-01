use super::icons::CHEVRON_DOWN;
use super::bar::Shell;
use super::chrome_view::Show;
use super::media::Look;
use super::{AMBER, BORDER, DIM, Font, HOVER, IN_USE, LINE, ROUND, ROW, ROW_LIST, Rect, S4, S8, S12, S16, SELECTED, Scroll, TEXT, Ui, ask, preview_tab};
use crate::agents::Agent;
use crate::preview::Page;
use crate::simulator::{Act, DOWNLOAD, Device, INSTALL, NO_XCODE, SELECT};
use accesskit::Role;
use glam::Vec2;
use serde_json::Value;

const SLIP: f32 = 8.0;

#[derive(Default)]
pub struct Side {
    udid: Option<String>,
    picking: bool,
    scroll: Scroll,
    held: Option<(Vec2, f32)>,
    used: bool,
    offered: bool,
}

impl Side {
    pub fn called(&mut self, tool: &str, args: &Value) {
        if tool == "simulator_list" {
            return;
        }
        if let Some(id) = args["udid"].as_str() {
            (self.udid, self.picking) = (Some(id.to_uppercase()), false);
        }
        self.offered |= !std::mem::replace(&mut self.used, true);
    }
}

pub(super) fn offer(page: &mut Page, room: bool) {
    if std::mem::take(&mut page.phone.offered) && !page.open {
        (page.chrome.on, page.open) = (Some(Show::Simulator), room);
    }
}

fn share(at: Vec2, r: Rect) -> [f64; 2] {
    [(at.x - r.x) / r.w, (at.y - r.y) / r.h].map(|v| v.clamp(0.0, 1.0) as f64)
}

fn command(ui: &mut Ui, said: &str, line: &str, tone: [u8; 4], view: Rect) -> f32 {
    let size = ui.px(13.0);
    let h = ui.wrapped(said, Vec2::new(view.x, view.y), size, tone, Font::Text, view.w, Some(view)).y + ui.px(S4);
    if line.is_empty() {
        return h;
    }
    let tall = ui.selectable(line, Vec2::new(view.x, view.y + h), size, TEXT, Font::Mono, view.w, Some(view)).y;
    let wide = ui.measure("Copy the command", size, Font::Text) + ui.px(24.0);
    let (r, clicked) = ask::button(ui, view.x + wide, view.y + h + tall + ui.px(S8), "Copy the command", false, "simulator-copy");
    if clicked {
        Ui::copy(line.into());
    }
    r.y + r.h + ui.px(S8) - view.y
}

impl Shell {
    pub(super) fn simulator_side(&mut self, ui: &mut Ui, a: &Agent, view: Rect) {
        let (size, row, gap) = (ui.px(13.0), ui.px(ROW_LIST), ui.px(S8));
        let key = self.config.key("preview");
        let previews = &mut self.previews;
        let page = previews.pages.entry(a.id.clone()).or_default();
        let (mut live, device) = previews.phones.look(page.phone.udid.as_deref());
        ui.live = true;
        let head = Rect { h: ui.px(ROW), ..view };
        let shut = Rect { x: head.x + head.w - row, w: row, ..head };
        if preview_tab::icon(ui, shut, "\u{E711}", &format!("Close the simulator view ({key})"), "simulator-close", true) {
            page.open = false;
        }
        let mut act = None;
        let mut end = shut.x - gap;
        let on = device.as_ref().filter(|d| d.booted() && !live.busy.contains_key(&d.udid));
        if let Some(d) = on {
            let (off, clicked) = ask::button(ui, end, head.y, "Stop", false, "simulator-off");
            ui.hint(off, &format!("Shut down {}", d.name));
            if clicked {
                act = Some(Act::Shutdown);
            }
            end = off.x - gap;
            if live.helper {
                let (home, clicked) = ask::button(ui, end, head.y, "Home", false, "simulator-home");
                ui.hint(home, &format!("Press the Home button of {}", d.name));
                if clicked {
                    act = Some(Act::Home);
                }
                end = home.x - gap;
            }
        }
        let all: &[Device] = live.devices.as_ref().and_then(|d| d.as_ref().ok()).map_or(&[], Vec::as_slice);
        let pick = Rect { w: (end - head.x).max(0.0), ..head };
        if !live.missing && !all.is_empty() {
            let name = device.as_ref().map_or("Choose a simulator", |d| d.name.as_str());
            let said = ui.fit(name, size, Font::Title, pick.w - ui.px(S8 + S16));
            let pick = Rect { w: ui.measure(&said, size, Font::Title) + ui.px(S8 * 2.0 + S16), ..pick };
            if ui.button(pick) {
                page.phone.picking ^= true;
            }
            ui.text_in(&said, Rect { x: pick.x + gap, ..pick }, size, TEXT, Font::Title, Some(head));
            ui.text_in(CHEVRON_DOWN, Rect { x: pick.x + pick.w - ui.px(S16 + S4), ..pick }, ui.px(10.0), DIM, Font::Icon, Some(head));
            ui.hint(pick, &device.as_ref().map_or("Choose a simulator".into(), |d| format!("{}, {}\nChoose another simulator", d.name, d.system)));
            ui.describe("simulator-pick", Role::Button, format!("{name}. Choose a simulator"), pick);
        }
        let mut room = Rect { y: head.y + head.h + gap, h: (view.h - head.h - gap).max(0.0), ..view };
        let line = Rect { h: (size * LINE).round(), ..room };
        let device = match (live.missing, &live.devices, device) {
            (true, ..) => {
                command(ui, NO_XCODE, SELECT, DIM, room);
                return;
            }
            (_, None, _) => return ui.loading("Looking for simulators", line, size, DIM, Some(room)),
            (_, Some(Err(e)), _) => {
                command(ui, &format!("Xcode did not list its simulators: {e}"), "", AMBER, room);
                return;
            }
            (_, Some(Ok(all)), _) if all.is_empty() => {
                command(ui, "Xcode has no iPhone simulator yet. Download one in a terminal with:", DOWNLOAD, DIM, room);
                return;
            }
            (_, _, Some(d)) if !page.phone.picking => d,
            (_, _, now) => {
                let inner = Rect { x: room.x, w: room.w, ..ui.well(room) };
                let content = all.len() as f32 * row;
                let top = ui.scroll_top(&mut page.phone.scroll, inner, content);
                for (i, d) in all.iter().enumerate() {
                    let r = Rect::new(inner.x, top + i as f32 * row, inner.w, row);
                    let seen = r.intersect(&inner);
                    if seen.h < 1.0 {
                        continue;
                    }
                    let is = now.as_ref().is_some_and(|n| n.udid == d.udid);
                    if is || ui.hovered(seen) {
                        ui.fill(seen, ui.px(ROUND), if is { SELECTED } else { HOVER });
                    }
                    let system = ui.measure(&d.system, size, Font::Text);
                    let dot = ui.px(6.0);
                    if d.booted() {
                        ui.fill(Rect::new(r.x + gap, (r.y + (r.h - dot) * 0.5).round(), dot, dot).intersect(&inner), dot * 0.5, IN_USE);
                    }
                    let label = Rect { x: r.x + ui.px(S8 + S12), w: (r.w - system - ui.px(S8 * 3.0 + S12)).max(0.0), ..r };
                    let said = ui.fit(&d.name, size, Font::Text, label.w);
                    ui.text_in(&said, label, size, TEXT, Font::Text, Some(inner));
                    ui.text_in(&d.system, Rect { x: r.x + r.w - system - gap, ..r }, size, DIM, Font::Text, Some(inner));
                    ui.describe(format!("simulator:{}", d.udid), Role::Button, format!("{}, {}{}", d.name, d.system, if d.booted() { ", started" } else { "" }), seen);
                    if ui.clicked(seen) {
                        (page.phone.udid, page.phone.picking) = (Some(d.udid.clone()), false);
                    }
                }
                return;
            }
        };
        if let Some(e) = live.error.clone() {
            let h = command(ui, &e, "", AMBER, room);
            room = Rect { y: room.y + h, h: (room.h - h).max(0.0), ..room };
        }
        let line = Rect { y: room.y, ..line };
        if let Some(busy) = live.busy.get(&device.udid) {
            ui.loading(&format!("{busy} {}", device.name), line, size, DIM, Some(room));
        } else if !device.booted() {
            let h = command(ui, &format!("{} ({}) is off.", device.name, device.system), "", DIM, room);
            let wide = ui.measure("Start", size, Font::Text) + ui.px(24.0);
            if ask::button(ui, room.x + wide, room.y + h, "Start", true, "simulator-start").1 {
                act = Some(Act::Boot);
            }
        } else if live.shots.contains_key(&device.udid) {
            if !live.helper {
                let h = command(ui, "To tap and swipe here, install AXe, a free command-line tool, in a terminal with:", INSTALL, DIM, room);
                room = Rect { y: room.y + h, h: (room.h - h).max(0.0), ..room };
            }
            let helper = live.helper;
            let shot = live.shots.get_mut(&device.udid).unwrap();
            let (shape, raster) = (shot.size, shot.key);
            let look = ui.newest(&device.udid, raster, || {
                let raster = shot.take();
                Box::new(move || raster)
            });
            if let Look::Ready(tex) = look {
                let k = (room.w / tex.w as f32).min(room.h / tex.h as f32);
                let at = Rect::new((room.x + (room.w - tex.w as f32 * k) * 0.5).round(), room.y, (tex.w as f32 * k).round(), (tex.h as f32 * k).round());
                ui.texture(&tex, at, room, [1.0; 4], ui.px(ROUND));
                ui.outline(at, ui.px(ROUND), BORDER);
                ui.describe("simulator-screen", Role::Image, format!("The screen of {}{}", device.name, if helper { ". Click to tap, drag to swipe" } else { "" }), at);
                if helper && ui.clicked(at) {
                    page.phone.held = ui.input.cursor.map(|c| (c, ui.time));
                }
                if let (Some((from, since)), Some(now)) = (page.phone.held, ui.input.cursor) {
                    let dot = ui.px(S16);
                    ui.fill(Rect::new(now.x - dot * 0.5, now.y - dot * 0.5, dot, dot).intersect(&at), dot * 0.5, IN_USE);
                    if !ui.input.down {
                        let to = (from.distance(now) > ui.px(SLIP)).then(|| share(now, at));
                        act = Some(Act::Touch { shape, from: share(from, at), to, secs: (ui.time - since) as f64 });
                    }
                }
            }
        } else {
            ui.loading(&format!("Waiting for the screen of {}", device.name), line, size, DIM, Some(room));
        }
        if !ui.input.down {
            page.phone.held = None;
        }
        drop(live);
        if let Some(act) = act {
            previews.phones.act(device.udid, act);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_is_a_share_of_the_picture() {
        let r = Rect::new(100.0, 50.0, 200.0, 400.0);
        assert_eq!(share(Vec2::new(200.0, 150.0), r), [0.5, 0.25]);
        assert_eq!(share(Vec2::new(900.0, 0.0), r), [1.0, 0.0], "a drag that ends outside stops at the edge");
    }

    #[test]
    fn the_first_use_by_an_agent_opens_the_view_and_a_look_at_the_list_does_not() {
        let mut page = Page::default();
        page.phone.called("simulator_list", &serde_json::json!({}));
        offer(&mut page, true);
        assert!(!page.open);
        page.phone.called("simulator_boot", &serde_json::json!({"udid": "abc"}));
        offer(&mut page, true);
        assert!(page.open && page.chrome.on == Some(Show::Simulator) && page.phone.udid.as_deref() == Some("ABC"));
        page.open = false;
        page.phone.called("simulator_tap", &serde_json::json!({"x": 1, "y": 1}));
        offer(&mut page, true);
        assert!(!page.open && page.phone.udid.is_some(), "closed, it stays closed");
    }
}
