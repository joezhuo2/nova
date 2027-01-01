use super::icons::STOP_ICON;
use super::anim::Rubber;
use super::bar::{Action, Shell, View, pills, stoppable};
use super::media::Look;
use super::{DIM, Font, LINE, LINK_LINE, ROUND, ROW_LIST, Rect, S4, S8, TEXT, Ui, inspect, preview_tab};
use crate::agents::Agent;
use crate::agents::chrome::Web;
use crate::preview::Page;
use crate::simulator::Simulators;
use accesskit::Role;
use glam::Vec2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Show {
    Page,
    Chrome,
    Simulator,
}

#[derive(Default)]
pub struct Side {
    pub on: Option<Show>,
    seen: bool,
    glide: Option<Rubber>,
}

pub(super) fn shown(page: &Page, web: bool, phones: &Simulators) -> Show {
    match page.chrome.on {
        Some(Show::Chrome) if web => Show::Chrome,
        Some(Show::Simulator) if phones.on => Show::Simulator,
        None if web && !page.started => Show::Chrome,
        None if phones.ready() && !page.started => Show::Simulator,
        _ => Show::Page,
    }
}

pub(super) fn offer(page: &mut Page, room: bool) {
    if !std::mem::replace(&mut page.chrome.seen, true) && !page.open {
        (page.chrome.on, page.open) = (Some(Show::Chrome), room);
    }
}

pub(super) fn switch(ui: &mut Ui, page: &mut Page, web: bool, phones: &Simulators, view: &mut Rect) -> Show {
    let on = shown(page, web, phones);
    let mut sides = vec![(Show::Page, "Preview", "The live page Nova holds for this chat")];
    sides.extend(web.then_some((Show::Chrome, "Chrome", "What the agent is doing in Chrome")));
    sides.extend(phones.on.then_some((Show::Simulator, "Simulator", "Apple's virtual iPhone on this Mac")));
    if sides.len() == 1 {
        return on;
    }
    let at = sides.iter().position(|s| s.0 == on).unwrap_or(0);
    let pos = page.chrome.glide.get_or_insert(Rubber::new(at as f32)).toward(at as f32, ui.motion_dt());
    let (names, tips): (Vec<&str>, Vec<String>) = sides.iter().map(|s| (s.1, s.2.to_string())).unzip();
    let row = Rect { h: ui.px(ROW_LIST), ..*view };
    if let Some(i) = pills(ui, &names, at, pos, row, "aside", &tips) {
        page.chrome.on = Some(sides[i].0);
    }
    let used = row.h + ui.px(S8);
    (view.y, view.h) = (view.y + used, (view.h - used).max(0.0));
    on
}

fn now(v: &View, a: &Agent, web: &Web) -> String {
    match (v.store.browsing(a), &a.pending_permission) {
        (true, Some(_)) => "Waiting for your answer".into(),
        (true, None) => web.doing.clone(),
        _ => "Not using Chrome right now".into(),
    }
}

impl Shell {
    pub(super) fn chrome_side(&mut self, ui: &mut Ui, v: &View, a: &Agent, web: &Web, view: Rect) -> Option<Action> {
        let (size, row, gap) = (ui.px(13.0), ui.px(ROW_LIST), ui.px(S8));
        let head = Rect { h: row, ..view };
        let mut action = None;
        let shut = Rect::new(head.x + head.w - row, head.y, row, row);
        if preview_tab::icon(ui, shut, "\u{E711}", &format!("Close the Chrome view ({})", self.config.key("preview")), "chrome-close", true) {
            self.previews.page(&a.id).open = false;
        }
        let mut end = shut.x - gap;
        if stoppable(v, a) {
            let (stop, clicked) = inspect::icon_button(ui, end, head, STOP_ICON, None);
            let tip = format!("Stop the agent ({})", self.config.key("stop"));
            ui.hint(stop, &tip);
            ui.describe("chrome-stop", Role::Button, tip, stop);
            if clicked {
                action = Some(Action::Stop(a.id.clone()));
            }
            end = stop.x - gap;
        }
        let site = [&web.title, &web.host].into_iter().find(|s| !s.is_empty()).map_or("Chrome", |s| s.as_str());
        let title = Rect { w: (end - head.x).max(0.0), ..head };
        let cut = ui.fit(site, size, Font::Title, title.w);
        ui.text_in(&cut, title, size, TEXT, Font::Title, Some(title));
        if cut != site {
            ui.hint(title, site);
        }
        ui.describe("chrome-site", Role::Label, format!("{site}, {}", web.host), title);
        let line = (size * LINE).round();
        let doing = Rect { y: head.y + head.h, h: line, ..view }.intersect(&view);
        let mut said = now(v, a, web);
        if !web.host.is_empty() && !web.title.is_empty() {
            said = format!("{said} \u{b7} {}", web.host);
        }
        let cut = ui.fit(&said, size, Font::Text, doing.w);
        ui.text_in(&cut, doing, size, DIM, Font::Text, Some(doing));
        ui.describe("chrome-doing", Role::Status, said, doing);
        let top = doing.y + line + gap;
        let room = Rect { y: top, h: (view.y + view.h - top).max(0.0), ..view };
        let note = match web.shot.as_ref().map(|s| ui.held(&a.id, s)) {
            Some(Look::Ready(tex)) => {
                let (w, h) = (tex.w as f32, tex.h as f32);
                let k = (room.w / w).min(room.h / h);
                let at = Rect::new((room.x + (room.w - w * k) * 0.5).round(), room.y, (w * k).round(), (h * k).round());
                ui.texture(&tex, at, room, [1.0; 4], ui.px(ROUND));
                ui.outline(at, ui.px(ROUND), if ui.hovered(at) { LINK_LINE } else { super::BORDER });
                ui.hint(at, "Bring Chrome to the front");
                ui.describe("chrome-picture", Role::Button, "The latest picture of the page. Bring Chrome to the front", at);
                if ui.clicked(at) {
                    (self.notice_ok, self.notice) = match self.repos.demo.is_some() {
                        true => (true, Some("The demo opens nothing".into())),
                        false => (false, (!crate::platform::raise_chrome(&web.title)).then(|| "No Chrome window could be brought to the front".into())),
                    };
                }
                return action;
            }
            Some(Look::Pending) => "Loading the picture\u{2026}",
            Some(Look::Failed) => "This picture could not be read",
            None => "No screenshot from Chrome yet",
        };
        ui.wrapped(note, Vec2::new(room.x, room.y + ui.px(S4)), size, DIM, Font::Text, room.w, Some(room));
        action
    }
}
