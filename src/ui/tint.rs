use super::{GROUND, Quad, RAISED, RAW, TILE, Ui};

pub const PAPER: [f32; 3] = [0.8714, 0.8550, 0.7913];
const PAPER_TILE: [f32; 3] = [0.9560, 0.9473, 0.9131];
const PAPER_RAISED: [f32; 3] = [1.0, 0.9911, 0.9734];
const SHADE: [f32; 3] = [0.8148, 0.7913, 0.7157];
const NEUTRAL: [(f32, f32); 7] = [(0.0, 0.985), (0.3, 0.95), (0.45, 0.82), (0.6, 0.58), (0.8, 0.375), (0.95, 0.25), (1.0, 0.2)];
const VIVID: [(f32, f32); 7] = [(0.0, 0.97), (0.3, 0.88), (0.45, 0.7), (0.6, 0.56), (0.7, 0.53), (0.85, 0.52), (1.0, 0.5)];
const WARM: [f32; 2] = [-0.0006, 0.0065];
const BODY: f32 = 4.6;
const MARK: f32 = 3.1;

fn curve(points: &[(f32, f32)], x: f32) -> f32 {
    let i = points.iter().rposition(|p| p.0 <= x).unwrap_or(0).min(points.len() - 2);
    let ((a, from), (b, to)) = (points[i], points[i + 1]);
    from + (to - from) * ((x - a) / (b - a)).clamp(0.0, 1.0)
}

fn to_lab([r, g, b]: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_lab([l, a, b]: [f32; 3]) -> [f32; 3] {
    let p = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let q = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * p - 3.307_711_6 * q + 0.230_969_94 * s,
        -1.268_438 * p + 2.609_757_4 * q - 0.341_319_38 * s,
        -0.004_196_086_3 * p - 0.703_418_6 * q + 1.707_614_7 * s,
    ]
}

fn within([l, mut a, mut b]: [f32; 3]) -> [f32; 3] {
    for _ in 0..24 {
        let c = from_lab([l, a, b]);
        if c.iter().all(|v| (-0.0005..=1.0005).contains(v)) {
            return c.map(|v| v.clamp(0.0, 1.0));
        }
        (a, b) = (a * 0.92, b * 0.92);
    }
    from_lab([l, 0.0, 0.0]).map(|v| v.clamp(0.0, 1.0))
}

fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn ratio(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn turned(rgb: [f32; 3], least: f32) -> [f32; 3] {
    let [l, a, b] = to_lab(rgb);
    let c = a.hypot(b);
    let vivid = ((c - 0.015) / 0.02).clamp(0.0, 1.0);
    let mut to = curve(&NEUTRAL, l) + (curve(&VIVID, l) + if least < BODY { 0.08 } else { 0.0 } - curve(&NEUTRAL, l)) * vivid;
    let grow = 1.4 + 0.04 / c.max(0.02);
    let [wa, wb] = WARM.map(|w| w * (1.0 - vivid));
    loop {
        let out = within([to, a * grow * vivid + wa, b * grow * vivid + wb]);
        if l < 0.55 || to < 0.1 || ratio(luma(out), luma(PAPER)) >= least {
            return out;
        }
        to -= 0.01;
    }
}

fn thicker(a: f32, by: f32) -> f32 {
    1.0 - (1.0 - a.clamp(0.0, 1.0)).powf(by)
}

fn ink([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    let [r, g, b] = turned([r, g, b], BODY);
    [r, g, b, thicker(a, 3.4)]
}

pub fn fill([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    let rgb = [r, g, b];
    if a <= 0.0 {
        return [r, g, b, a];
    }
    if let Some((_, to)) = [(GROUND, PAPER), (TILE, PAPER_TILE), (RAISED, PAPER_RAISED)].into_iter().find(|p| p.0 == rgb) {
        return [to[0], to[1], to[2], a];
    }
    let [l, x, y] = to_lab(rgb);
    let vivid = x.hypot(y) > 0.025;
    if l < 0.5 && a < 0.95 && !vivid {
        return [SHADE[0], SHADE[1], SHADE[2], a];
    }
    let [r, g, b] = turned(rgb, MARK);
    [r, g, b, thicker(a, if vivid { 2.0 } else { 4.0 })]
}

fn lin(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn byte(c: f32) -> u8 {
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

pub fn text([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let [r, g, b, a] = ink([lin(r), lin(g), lin(b), a as f32 / 255.0]);
    [byte(r), byte(g), byte(b), (a * 255.0).round() as u8]
}

fn part<const N: usize>(from: [f32; N], to: [f32; N], t: f32) -> [f32; N] {
    if t >= 1.0 { to } else { std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t) }
}

impl Quad {
    fn lighten(&mut self, t: f32) {
        let kind = self.extra[0];
        let (own, glass) = (kind == 0.0 && self.extra[2] == RAW, self.params[2] > 2.5);
        if own || glass || kind > 5.5 {
            return;
        }
        if kind == 3.0 {
            if self.color != [1.0; 4] {
                self.color = part(self.color, ink(self.color), t);
            }
            return;
        }
        self.color = part(self.color, fill(self.color), t);
        if !(kind == 4.0 && self.extra[3] > 0.5) {
            self.border = part(self.border, fill(self.border), t);
        }
    }
}

impl Ui {
    pub fn lit(&self) -> bool {
        self.light >= 0.5
    }

    pub fn ground_color(&self) -> [f32; 3] {
        part(GROUND, PAPER, self.light)
    }

    pub(super) fn lighten_quads(&mut self) {
        let t = self.light;
        if t > 0.0 {
            self.quads.iter_mut().for_each(|q| q.lighten(t));
        }
    }

    pub fn lighten(&mut self) {
        let t = self.light;
        if t <= 0.0 {
            return;
        }
        self.lighten_quads();
        let mut last = ([0; 4], [0; 4]);
        for item in &mut self.texts {
            if item.color != last.0 {
                let (from, to) = (item.color.map(f32::from), text(item.color).map(f32::from));
                last = (item.color, part(from, to, t).map(|c| c.round() as u8));
            }
            item.color = last.1;
        }
    }

    pub fn raw(&mut self) {
        if let Some(q) = self.quads.last_mut() {
            q.extra[2] = RAW;
        }
    }

    pub fn swatch(&mut self, rect: super::Rect, color: [f32; 4]) {
        self.fill(rect, rect.w, color);
        self.raw();
        if self.lit() {
            let line = self.px(1.0);
            let q = self.quads.last_mut().unwrap();
            (q.border, q.params[1]) = ([0.0, 0.0, 0.0, 0.3], line);
        }
    }

    pub fn reveal(&mut self, at: glam::Vec2, reach: f32) {
        let soft = self.px(40.0);
        let far = glam::Vec2::new(at.x.max(self.size.x - at.x), at.y.max(self.size.y - at.y)).length() + soft;
        self.quads.push(Quad { rect: [0.0, 0.0, self.size.x, self.size.y], color: [1.0; 4], border: [at.x, at.y, 0.0, 0.0], params: [0.0, 0.0, 0.0, 1.0], extra: [8.0, far * reach, soft, 0.0] });
    }

    pub fn shadow(&mut self, rect: super::Rect, radius: f32, opacity: f32) {
        if self.light <= 0.0 || self.contrast {
            return;
        }
        let blur = self.px(18.0);
        self.quads.push(Quad {
            rect: [rect.x - blur, rect.y - blur + self.px(5.0), rect.w + blur * 2.0, rect.h + blur * 2.0],
            color: [0.0, 0.0, 0.0, 0.16 * self.light],
            border: [0.0; 4],
            params: [radius, blur, 0.0, opacity],
            extra: [7.0, 0.0, 0.0, 0.0],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ADDED, AMBER, CAUTION, DIM, FAINT, RED, REMOVED, TEXT, syntax::Tone};
    use super::*;

    fn seen(c: [u8; 4], ground: [f32; 3]) -> f32 {
        let [r, g, b, a] = text(c);
        let (c, a) = ([lin(r), lin(g), lin(b)], a as f32 / 255.0);
        ratio(luma(std::array::from_fn(|i| c[i] * a + ground[i] * (1.0 - a))), luma(ground))
    }

    #[test]
    fn every_text_colour_reads_on_every_light_ground() {
        let named = [TEXT, DIM, FAINT, AMBER, CAUTION, RED, ADDED, REMOVED];
        let code = [Tone::Comment, Tone::Quoted, Tone::Number, Tone::Keyword].into_iter().filter_map(Tone::color);
        let ansi = crate::term::PALETTE.iter().map(|c| [c[0], c[1], c[2], 255]);
        let models = [0xFFD36Bu32, 0xFF8A3C, 0x9CC4FF, 0xEAF4FF, 0x8A8F98, 0x7FE3C4, 0xB69CFF, 0xFF8FC7].map(|c| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
        for c in named.into_iter().chain(code).chain(ansi).chain(models) {
            for (name, ground) in [("ground", PAPER), ("tile", PAPER_TILE), ("raised", PAPER_RAISED)] {
                assert!(seen(c, ground) >= 4.5, "{c:?} on {name}: {:.2}", seen(c, ground));
            }
        }
    }

    #[test]
    fn light_turns_grounds_to_paper_and_white_washes_to_ink() {
        assert_eq!(fill([GROUND[0], GROUND[1], GROUND[2], 0.5]), [PAPER[0], PAPER[1], PAPER[2], 0.5]);
        assert!(luma(PAPER) < luma(PAPER_TILE) && luma(PAPER_TILE) < luma(PAPER_RAISED), "tiles rise from the ground as they do in dark");
        let hover = fill(super::super::HOVER);
        assert!(luma([hover[0], hover[1], hover[2]]) < 0.05 && (0.04..0.12).contains(&hover[3]), "{hover:?}");
        for c in [0xFFD36Bu32, 0xFF8A3C, 0x9CC4FF, 0xEAF4FF, 0x8A8F98] {
            let [r, g, b, a] = fill([lin((c >> 16) as u8), lin((c >> 8) as u8), lin(c as u8), 1.0]);
            assert!(a == 1.0 && ratio(luma([r, g, b]), luma(PAPER)) >= 3.0, "{c:06X} as a dot");
        }
        assert_eq!(fill([1.0, 1.0, 1.0, 0.0])[3], 0.0, "nothing stays nothing");
    }

    #[test]
    fn the_colour_space_round_trips() {
        for c in [[0.2, 0.5, 0.9], [1.0, 1.0, 1.0], [0.0, 0.0, 0.0], [0.7, 0.1, 0.05]] {
            assert!(from_lab(to_lab(c)).iter().zip(c).all(|(a, b)| (a - b).abs() < 1e-3), "{c:?}");
        }
    }

    #[test]
    fn dark_leaves_every_colour_alone_and_pictures_keep_theirs_in_light() {
        let mut ui = Ui::bare();
        ui.begin(glam::Vec2::new(100.0, 100.0), 1.0, 0.016);
        let r = super::super::Rect::new(0.0, 0.0, 10.0, 10.0);
        ui.fill(r, 0.0, super::super::HOVER);
        ui.fill(r, 0.0, [0.2, 0.4, 0.9, 1.0]);
        ui.raw();
        ui.quads.push(Quad { rect: [0.0; 4], color: [1.0; 4], border: [0.0, 0.0, 1.0, 1.0], params: [0.0; 4], extra: [3.0, 0.0, 0.0, 0.0] });
        let bytes = |ui: &Ui| bytemuck::cast_slice::<Quad, u8>(&ui.quads).to_vec();
        let before = bytes(&ui);
        ui.lighten();
        assert_eq!(bytes(&ui), before);
        ui.light = 1.0;
        ui.lighten();
        let each = size_of::<Quad>();
        assert_ne!(bytes(&ui)[..each], before[..each]);
        assert_eq!(bytes(&ui)[each..], before[each..], "a colour of its own and a picture do not turn");
    }
}
