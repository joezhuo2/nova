use super::Ui;
use super::media::{Job, Look, Raster, SIDE};
use mermaid_rs_renderer::{RenderOptions, Theme};
use resvg::{tiny_skia, usvg};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// How long a diagram's source must stay the same before it is drawn, so a streaming reply is not drawn at every step.
const SETTLE: f32 = 0.3;

pub fn is_mermaid(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("mermaid")
}

fn theme(light: bool) -> Theme {
    let mut t = Theme::modern();
    // Segoe UI is what the renderer's own text measuring finds on Windows, so labels fit their boxes
    t.font_family = "Segoe UI, sans-serif".into();
    let [text, fill, edge, line, faint, second, back, note, note_edge] = if light {
        ["#2b2a27", "#ffffff", "#8f8b80", "#6b675e", "#c4bfb2", "#f0eee6", "#f5f3ec", "#fbf0d0", "#a88a3a"]
    } else {
        ["#eceef4", "#1b1d23", "#5d6678", "#a3acbd", "#3d4452", "#22252c", "#16181d", "#2b2618", "#8a7440"]
    };
    for (field, value) in [
        (&mut t.background, "none"),
        (&mut t.edge_label_background, "none"),
        (&mut t.primary_color, fill),
        (&mut t.secondary_color, second),
        (&mut t.tertiary_color, back),
        (&mut t.primary_text_color, text),
        (&mut t.text_color, text),
        (&mut t.primary_border_color, edge),
        (&mut t.line_color, line),
        (&mut t.cluster_background, back),
        (&mut t.cluster_border, faint),
        (&mut t.sequence_actor_fill, fill),
        (&mut t.sequence_actor_border, edge),
        (&mut t.sequence_actor_line, faint),
        (&mut t.sequence_note_fill, note),
        (&mut t.sequence_note_border, note_edge),
        (&mut t.sequence_activation_fill, second),
        (&mut t.sequence_activation_border, edge),
        (&mut t.pie_title_text_color, text),
        (&mut t.pie_section_text_color, text),
        (&mut t.pie_legend_text_color, text),
        (&mut t.pie_outer_stroke_color, edge),
    ] {
        *field = value.into();
    }
    t
}

fn render(src: &str, light: bool, scale: f32, fit: f32, fonts: Arc<usvg::fontdb::Database>) -> Option<Raster> {
    let svg = mermaid_rs_renderer::render_with_options(src, RenderOptions { theme: theme(light), layout: Default::default() }).ok()?;
    let tree = usvg::Tree::from_str(&svg, &usvg::Options { fontdb: fonts, ..Default::default() }).ok()?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let s = ((scale.min(fit / w) * 64.0).floor() / 64.0).min(SIDE as f32 / w).min(SIDE as f32 / h);
    let mut pixmap = tiny_skia::Pixmap::new((w * s).ceil() as u32, (h * s).ceil() as u32)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(s, s), &mut pixmap.as_mut());
    Some(Raster { w: pixmap.width(), h: pixmap.height(), pixels: straight(&pixmap), meta: [w, h] })
}

pub fn straight(pixmap: &tiny_skia::Pixmap) -> Vec<u8> {
    pixmap.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }).collect()
}

impl Ui {
    /// A Mermaid diagram drawn at the UI scale, narrowed to `fit` when it is wider.
    pub fn diagram(&mut self, src: &str, fit: f32) -> Look {
        let mut hasher = DefaultHasher::new();
        let light = self.lit();
        ("mermaid", src, light).hash(&mut hasher);
        let family = hasher.finish();
        let fonts = self.media.fonts.get_or_insert_with(|| Arc::new(self.fonts.db().clone())).clone();
        let (scale, time) = (self.scale, self.time);
        let job = |scale: f32, fit: f32| {
            let src = src.to_string();
            move || -> Job { Box::new(move || render(&src, light, scale, fit, fonts)) }
        };
        let Some(last) = self.media.latest(family, time) else {
            return self.media.look(family, family, time, SETTLE, false, job(scale, fit));
        };
        let s = (scale.min(fit / last.meta[0]) * 64.0).floor() / 64.0;
        if (last.w as f32 - (last.meta[0] * s).ceil()).abs() <= 1.0 {
            return Look::Ready(last);
        }
        (family, s.to_bits()).hash(&mut hasher);
        self.media.look(hasher.finish(), family, time, SETTLE, false, job(s, f32::INFINITY))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mermaid_fence_is_found_by_its_language() {
        assert!(is_mermaid("mermaid") && is_mermaid("Mermaid") && !is_mermaid("rust") && !is_mermaid(""));
        let doc = super::super::markdown::parse("```mermaid\nflowchart LR\n  A --> B\n```");
        assert_eq!(doc, [super::super::markdown::Piece::Code { lang: "mermaid".into(), text: "flowchart LR\n  A --> B".into() }]);
    }

    #[test]
    fn a_flowchart_and_a_sequence_diagram_render_light_on_clear_and_bad_source_fails() {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_font_data(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
        let fonts = Arc::new(fonts);
        for src in ["flowchart LR\n  A[Request] --> B{Token left?}\n  B -- no --> C[429]", "sequenceDiagram\n  Client->>API: GET /orders\n  API-->>Client: 429"] {
            let r = render(src, false, 2.0, 600.0, fonts.clone()).unwrap_or_else(|| panic!("{src} did not render"));
            assert!(r.w <= 600 && r.h > 0, "fitted to the width: {}x{}", r.w, r.h);
            assert_eq!(r.pixels[3], 0, "no background plate");
            let lit = r.pixels.chunks(4).filter(|p| p[3] > 200).map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32).max().unwrap_or(0);
            assert!(lit > 3 * 160, "light strokes or text: {lit}");
            let dark = render(src, true, 2.0, 600.0, fonts.clone()).unwrap().pixels.chunks(4).filter(|p| p[3] > 200).map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32).min();
            assert!(dark.is_some_and(|d| d < 3 * 110), "dark strokes or text on paper: {dark:?}");
        }
        assert!(render("not a diagram at all", false, 2.0, 600.0, fonts).is_none(), "bad source falls back to the code block");
    }
}
