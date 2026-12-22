use super::*;
use crate::artifacts::Card;
use crate::ui::{BUBBLE, artifacts};

const NONE: &str = "Nothing here yet. Word, Excel, PowerPoint, PDF and HTML files your agents make, and pages they publish to claude.ai, show up here";

pub(super) struct Made {
    id: String,
    title: String,
    cards: Vec<Card>,
}

impl Shell {
    pub fn toggle_artifacts(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.artifacts && self.open) {
            return (p.closing, self.open) = (true, false);
        }
        self.focus_on(ui, "", Panel { artifacts: true, ..Panel::default() });
    }

    pub(super) fn artifacts_card(&mut self, ui: &mut Ui, store: &Store, p: &mut Panel, area: Rect) {
        let (size, small) = (ui.px(13.0), ui.px(12.0));
        ui.fill(area, ui.px(8.0), BUBBLE);
        let pad = ui.px(8.0);
        let view = Rect::new(area.x + pad, area.y + pad, area.w - pad * 2.0, (area.h - pad * 2.0).max(0.0));
        if ui.time - self.made.0 > 2.0 {
            let mut all: Vec<Made> = store
                .agents
                .iter()
                .filter(|a| !a.made.is_empty())
                .map(|a| {
                    let mut cards = ui.cards(a);
                    cards.sort_by_key(|c| std::cmp::Reverse(c.at));
                    let title = a.title.lines().next().filter(|t| !t.is_empty()).unwrap_or("Untitled agent").to_string();
                    Made { id: a.id.clone(), title, cards }
                })
                .filter(|m| !m.cards.is_empty())
                .collect();
            all.sort_by_key(|m| std::cmp::Reverse(m.cards[0].at));
            self.made = (ui.time, all);
        }
        self.made.1.retain(|m| store.get(&m.id).is_some());
        if self.made.1.is_empty() {
            let inset = ui.px(8.0);
            let h = ui.wrapped_height(NONE, size, view.w - inset * 2.0) + inset * 2.0;
            ui.wrapped(NONE, Vec2::new(view.x + inset, view.y + inset), size, DIM, Font::Text, view.w - inset * 2.0, Some(view));
            ui.describe("artifacts-none", Role::Label, NONE, Rect { h, ..view }.intersect(&view));
            p.scroll.content = h;
            return;
        }
        let (head, card, gap) = (ui.px(30.0), artifacts::height(ui), ui.px(6.0));
        let tall: f32 = self.made.1.iter().map(|m| head + m.cards.len() as f32 * (card + gap)).sum();
        let mut y = ui.scroll_top(&mut p.scroll, view, tall);
        for m in &self.made.1 {
            let r = Rect::new(view.x, y, view.w, head);
            y += head;
            let shown = r.intersect(&view);
            if shown.h >= 1.0 {
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(7.0), HOVER);
                }
                let label = Rect { x: r.x + pad, w: r.w - pad * 2.0, ..r };
                let title = ui.fit(&m.title, small, Font::Text, label.w);
                ui.text_in(&title, label, small, DIM, Font::Text, Some(view));
                ui.hint(shown, &format!("{}\nOpens the chat that made these", m.title));
                ui.describe(format!("artifacts-chat:{}", m.id), Role::Button, format!("Open the chat {}", m.title), shown);
                if ui.clicked(shown) {
                    self.reveal = Some((m.id.clone(), None));
                }
            }
            for (k, c) in m.cards.iter().enumerate() {
                artifacts::card(ui, c, Rect::new(view.x, y, view.w, card), view, &format!("made:{}:{k}", m.id));
                y += card + gap;
                if let Some((path, _)) = ui.preview.take() {
                    self.reveal = Some((m.id.clone(), Some(path)));
                }
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
    }
}
