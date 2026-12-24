use super::library_card::{Traits, sorted};
use super::*;
use crate::artifacts::Card;
use crate::ui::artifacts;

const NONE: &str = "Nothing here yet. Word, Excel, PowerPoint, PDF and HTML files your agents make, and pages they publish to claude.ai, show up here";

pub(super) struct Made {
    pub id: String,
    pub title: String,
    pub cards: Vec<Card>,
}

fn word(kind: &str) -> String {
    match kind {
        "docx" => "Word".into(),
        "xlsx" => "Excel".into(),
        "pptx" => "PowerPoint".into(),
        "html" | "htm" => "HTML".into(),
        "pdf" => "PDF".into(),
        _ => "Pages on claude.ai".into(),
    }
}

impl Shell {
    pub fn toggle_artifacts(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.artifacts && self.open) {
            return (p.closing, self.open) = (true, false);
        }
        self.focus_on(ui, "", Panel { artifacts: true, ..Panel::default() });
    }

    pub(super) fn read_made(&mut self, ui: &mut Ui, store: &Store) {
        let makers = || store.agents.iter().filter(|a| !a.made.is_empty());
        if ui.time - self.made.0 > 2.0 && ui.cards_known(&makers().collect::<Vec<_>>()) {
            let mut all: Vec<Made> = makers()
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
        let here: std::collections::HashSet<&str> = store.agents.iter().map(|a| a.id.as_str()).collect();
        self.made.1.retain(|m| here.contains(m.id.as_str()));
    }

    pub(super) fn artifacts_card(&mut self, ui: &mut Ui, store: &Store, p: &mut Panel, area: Rect) {
        let (size, small) = (ui.px(13.0), ui.px(12.0));
        let view = ui.well(area);
        self.read_made(ui, store);
        if self.made.1.is_empty() {
            let none = if self.made.0 == f32::MIN { "Looking for documents…" } else { NONE };
            let inset = ui.px(8.0);
            let h = ui.wrapped_height(none, size, view.w - inset * 2.0) + inset * 2.0;
            ui.wrapped(none, Vec2::new(view.x + inset, view.y + inset), size, DIM, Font::Text, view.w - inset * 2.0, Some(view));
            ui.describe("artifacts-none", Role::Label, none, Rect { h, ..view }.intersect(&view));
            p.scroll.content = h;
            return;
        }
        let (head, card, gap) = (ui.px(ROW), artifacts::height(ui), ui.px(S8));
        let by = self.library.by(library_card::LIBRARY, 0);
        let mut all: Vec<(&Made, usize)> = self.made.1.iter().flat_map(|m| (0..m.cards.len()).map(move |k| (m, k))).collect();
        if by != "Newest" {
            let traits: Vec<Traits> = all.iter().map(|(m, k)| Traits { name: m.cards[*k].name.clone(), kind: word(m.cards[*k].kind), ..Traits::default() }).collect();
            all = sorted(by, &traits).into_iter().map(|i| all[i]).collect();
        }
        let groups: Vec<&[(&Made, usize)]> = all.chunk_by(|a, b| match by {
            "Newest" => a.0.id == b.0.id,
            "Type" => word(a.0.cards[a.1].kind) == word(b.0.cards[b.1].kind),
            _ => true,
        }).collect();
        let titled = if by == "Name" { 0.0 } else { head };
        let tall = groups.len() as f32 * titled + all.len() as f32 * (card + gap);
        let mut y = ui.scroll_top(&mut p.scroll, view, tall);
        for group in groups {
            let r = Rect::new(view.x, y, view.w, titled);
            y += titled;
            let m = group[0].0;
            let shown = r.intersect(&view);
            if shown.h >= 1.0 && by == "Type" {
                let kind = word(m.cards[group[0].1].kind);
                ui.text_in(&kind, Rect { x: r.x + ui.px(S8), w: r.w - ui.px(S16), ..r }, small, DIM, Font::Text, Some(view));
                ui.describe(format!("artifacts-type:{kind}"), Role::Heading, kind.clone(), shown);
            } else if shown.h >= 1.0 {
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let label = Rect { x: r.x + ui.px(S8), w: r.w - ui.px(S16), ..r };
                let title = ui.fit(&crate::privacy::chat(&m.id, &m.title), small, Font::Text, label.w);
                ui.text_in(&title, label, small, DIM, Font::Text, Some(view));
                ui.hint(shown, &format!("{}\nOpens the chat that made these", crate::privacy::chat(&m.id, &m.title)));
                ui.describe(format!("artifacts-chat:{}", m.id), Role::Button, format!("Open the chat {}", crate::privacy::chat(&m.id, &m.title)), shown);
                if ui.clicked(shown) {
                    self.reveal = Some((m.id.clone(), None));
                }
            }
            for &(m, k) in group {
                let c = &m.cards[k];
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
