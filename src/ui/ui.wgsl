struct Globals {
    viewport: vec4<f32>,
};

struct Quad {
    rect: vec4<f32>,
    color: vec4<f32>,
    border: vec4<f32>,
    params: vec4<f32>,   // radius, border width, glass (2 = popup, 3 = lens), opacity
    extra: vec4<f32>,    // kind, then beam: phase | specular: cursor x, cursor y, intensity | arc: share | spectrum: hue (<0 every hue)
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> quads: array<Quad>;
@group(0) @binding(2) var backdrop: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;
@group(0) @binding(4) var thumbs: texture_2d<f32>;
@group(0) @binding(5) var sharp: texture_2d<f32>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) idx: u32,
};

@vertex
fn vs_quad(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    let q = quads[ii];
    let corner = vec2<f32>(f32(vi == 1u || vi == 2u || vi == 4u), f32(vi == 2u || vi == 4u || vi == 5u));
    let local = (corner * 2.0 - 1.0) * (q.rect.zw * 0.5 + 1.0);
    let p = q.rect.xy + q.rect.zw * 0.5 + local;
    var o: VOut;
    o.pos = vec4<f32>(p.x / g.viewport.x * 2.0 - 1.0, 1.0 - p.y / g.viewport.y * 2.0, 0.0, 1.0);
    o.local = local;
    o.idx = ii;
    return o;
}

const LENS_REACH: f32 = 1.18;
const LENS_SPLIT: f32 = 0.03;
const LENS_CLEAR: f32 = 0.8;
const LENS_MID: f32 = 0.22;
const LENS_TAPS: u32 = 16u;
const GLASS_LUMA: f32 = 0.022;
const GLASS_CHROMA: f32 = 0.4;
const GLASS_HOT_CHROMA: f32 = 0.08;

fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn lens_bend(p: vec2<f32>, half: vec2<f32>, r: f32, tall: f32) -> f32 {
    let c = abs(p) - half + r;
    let d = length(max(c, vec2<f32>(0.0))) + min(max(c.x, c.y), 0.0) - r;
    return 1.0 - 0.93 / (1.0 + exp(1.7 * (d / tall + 0.035) / 0.145));
}

fn folded(p: vec2<f32>, half: vec2<f32>) -> vec2<f32> {
    let span = half * 4.0;
    let t = p + half;
    let w = t - span * floor(t / span);
    return half - abs(w - half * 2.0);
}

fn perimeter(p: vec2<f32>, half: vec2<f32>) -> f32 {
    let q = clamp(p, -half, half);
    let size = half * 2.0;
    let near = half - abs(q);
    var s = q.x + half.x;
    if (near.y < near.x) {
        if (q.y > 0.0) {
            s = size.x * 2.0 + size.y - s;
        }
    } else if (q.x > 0.0) {
        s = size.x + q.y + half.y;
    } else {
        s = size.x * 2.0 + size.y + half.y - q.y;
    }
    return s / (2.0 * (size.x + size.y));
}

fn around(a: f32, b: f32) -> f32 {
    return abs(fract(a - b + 0.5) - 0.5);
}

@fragment
fn fs_quad(i: VOut) -> @location(0) vec4<f32> {
    let q = quads[i.idx];
    let px = g.viewport.z;
    let half = q.rect.zw * 0.5;
    let r = min(q.params.x, min(half.x, half.y));
    let c = abs(i.local) - half + r;
    let d = length(max(c, vec2<f32>(0.0))) + min(max(c.x, c.y), 0.0) - r;
    let inside = clamp(0.5 - d, 0.0, 1.0);
    let w = q.params.y;
    let hair = smoothstep(-w - 0.6, -w + 0.6, d) * inside;
    if (q.extra.x > 5.5) {
        let f = clamp(i.local / q.rect.zw + 0.5, vec2<f32>(0.0), vec2<f32>(1.0));
        var hsv = vec3<f32>(f.x, 1.0, 1.0);
        if (q.extra.y >= 0.0) {
            hsv = vec3<f32>(q.extra.y, f.x, 1.0 - f.y);
        }
        let k = vec3<f32>(5.0, 3.0, 1.0) + hsv.x * 6.0;
        let m = k - 6.0 * floor(k / 6.0);
        let s = hsv.z - hsv.z * hsv.y * clamp(min(m, 4.0 - m), vec3<f32>(0.0), vec3<f32>(1.0));
        let lin = select(pow((s + 0.055) / 1.055, vec3<f32>(2.4)), s / 12.92, s <= vec3<f32>(0.04045));
        let sa = inside * q.params.w;
        return vec4<f32>(lin * sa, sa);
    }
    if (q.extra.x > 4.5) {
        let da = hair * step(fract(perimeter(i.local, half) * q.extra.y), 0.58) * q.border.a;
        let fa = q.color.a * inside * (1.0 - da);
        return vec4<f32>(q.border.rgb * da + q.color.rgb * fa, da + fa) * q.params.w;
    }
    if (q.extra.x > 3.5) {
        let mid = half.x - w * 0.5;
        let band = abs(length(i.local) - mid) - w * 0.5;
        var turn = atan2(i.local.x, -i.local.y);
        if (turn < 0.0) {
            turn = turn + 6.2831853;
        }
        let end = q.extra.y * 6.2831853;
        var arc = band;
        if (turn > end) {
            let tip = vec2<f32>(sin(end), -cos(end)) * mid;
            arc = min(length(i.local - vec2<f32>(0.0, -mid)), length(i.local - tip)) - w * 0.5;
        }
        if (q.extra.w > 0.5) {
            arc = max(band, max(q.extra.z * 6.2831853 - turn, turn - end) * length(i.local));
        }
        let fa = clamp(0.5 - arc, 0.0, 1.0) * q.color.a * step(0.0005, q.extra.y);
        let ta = clamp(0.5 - band, 0.0, 1.0) * q.border.a * (1.0 - fa);
        return vec4<f32>(q.color.rgb * fa + q.border.rgb * ta, fa + ta) * q.params.w;
    }
    if (q.extra.x > 2.5) {
        let f = clamp(i.local / q.rect.zw + 0.5, vec2<f32>(0.0), vec2<f32>(1.0));
        let c = textureSampleLevel(thumbs, samp, mix(q.border.xy, q.border.zw, f), 0.0) * q.color;
        let ia = c.a * inside * q.params.w;
        return vec4<f32>(c.rgb * ia, ia);
    }
    if (q.extra.x > 1.5) {
        let at = perimeter(i.local, half);
        let spot = perimeter(q.extra.yz, half);
        let key = 1.0 - smoothstep(0.04, 0.16, around(at, spot));
        let back = 1.0 - smoothstep(0.04, 0.16, around(at, spot + 0.5));
        let streak = max(key, back * 0.45);
        let glow = streak * 0.2 * exp(-abs(d + w * 0.5) / (5.0 * px)) * inside;
        let light = clamp((hair * streak + glow) * q.extra.w, 0.0, 1.0);
        let base = hair * 0.6 * (1.0 - light);
        return vec4<f32>(q.border.rgb * light + q.color.rgb * base, light + base) * q.params.w;
    }
    if (q.extra.x > 0.5) {
        let behind = fract(q.extra.y - perimeter(i.local, half));
        var lobe = max(exp(-behind * 8.0), exp((behind - 1.0) * 28.0));
        if (q.extra.y < 0.0) {
            lobe = 0.35;
        }
        let glow = exp(d / (5.0 * px)) * 0.25 * inside * lobe;
        let light = clamp((hair + glow) * lobe + hair * 0.06, 0.0, 1.0) * q.border.a * q.params.w;
        return vec4<f32>(mix(q.border.rgb, q.color.rgb, clamp(min(behind, 1.0 - behind) * 5.0, 0.0, 1.0)) * light, light);
    }
    var rgb = q.color.rgb;
    var a = q.color.a;
    var rim = 1.0 - 0.65 * clamp(i.local.y / half.y * 0.5 + 0.5, 0.0, 1.0);
    if (q.params.z > 2.5) {
        let tall = min(q.rect.w, q.rect.z);
        let mid = i.pos.xy - i.local;
        let glow = textureSampleLevel(backdrop, samp, i.pos.xy / g.viewport.xy, 0.0).rgb * 0.22;
        var lensed = vec3<f32>(0.0);
        for (var k = 0u; k < LENS_TAPS; k++) {
            let at = i.local + vec2<f32>(fract(f32(k) * 0.618034 + 0.5), (f32(k) + 0.5) / f32(LENS_TAPS)) - 0.5;
            let off = vec2<f32>(at.x / half.x, 1.0) * lens_bend(at, half, r, tall) * LENS_REACH * tall;
            lensed += aces(glow + vec3<f32>(
                textureSampleLevel(sharp, samp, (mid + folded(at + off, half)) / g.viewport.xy, 0.0).r,
                textureSampleLevel(sharp, samp, (mid + folded(at + off * (1.0 - LENS_SPLIT), half)) / g.viewport.xy, 0.0).g,
                textureSampleLevel(sharp, samp, (mid + folded(at + off * (1.0 - LENS_SPLIT * 2.0), half)) / g.viewport.xy, 0.0).b,
            ));
        }
        let top = clamp(0.5 - i.local.y / half.y * 0.5, 0.0, 1.0);
        let soft = d / (0.16 * tall);
        let lit = smoothstep(0.01, 0.3, dot(aces(glow * 4.5), vec3<f32>(0.2126, 0.7152, 0.0722)));
        let ring = hair * mix(0.01, 0.022, top) * (1.0 + lit) + 0.022 * exp(-soft * soft) * lit;
        let clear = mix(LENS_MID, LENS_CLEAR, smoothstep(0.1, 0.45, lens_bend(i.local, half, r, tall)));
        rgb = mix(lensed / f32(LENS_TAPS) * clear, vec3<f32>(1.0), ring);
        a = inside * q.params.w;
        return vec4<f32>(rgb * a, a);
    }
    if (q.params.z > 0.5) {
        let blur = textureSampleLevel(backdrop, samp, i.pos.xy / g.viewport.xy, 0.0).rgb;
        let lit = aces(blur * 0.9);
        let lum = dot(lit, vec3<f32>(0.2126, 0.7152, 0.0722));
        let calm = mix(vec3<f32>(lum), lit, mix(GLASS_CHROMA, GLASS_HOT_CHROMA, smoothstep(0.02, 0.25, lum)));
        rgb = mix(calm * min(1.0, GLASS_LUMA / max(lum, 0.0001)), q.color.rgb, q.color.a);
        a = 1.0;
        if (q.border.a < 0.99 && q.params.z < 1.5) {
            let u = (i.local.x / half.x * 0.5 + i.local.y / half.y * 0.866) / 1.366 * 0.5 + 0.5;
            rim = 2.5 * mix(mix(1.0, 0.14, smoothstep(0.0, 0.45, u)), 0.6, smoothstep(0.6, 1.0, u));
        }
    }
    let edge = clamp(d + w + 0.5, 0.0, 1.0) * min(q.border.a * rim, 1.0);
    rgb = mix(rgb, q.border.rgb, edge);
    a = (a + (1.0 - a) * edge) * inside * q.params.w;
    return vec4<f32>(rgb * a, a);
}
