struct Globals {
    viewport: vec4<f32>,
};

struct Quad {
    rect: vec4<f32>,
    color: vec4<f32>,
    border: vec4<f32>,
    params: vec4<f32>,   // radius, border width, glass, opacity
    extra: vec4<f32>,    // kind, then beam: phase | specular: cursor x, cursor y, intensity
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> quads: array<Quad>;
@group(0) @binding(2) var backdrop: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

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

const GLASS_LUMA: f32 = 0.035;

fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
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
    if (q.params.z > 0.5) {
        var n = vec2<f32>(f32(c.x > c.y), f32(c.x <= c.y));
        let corner = max(c, vec2<f32>(0.0));
        if (corner.x + corner.y > 0.0) {
            n = normalize(corner);
        }
        let bezel = 18.0 * px;
        let lens = clamp(1.0 + d / bezel, 0.0, 1.0);
        let uv = i.pos.xy / g.viewport.xy;
        let off = n * sign(i.local) * lens * lens * bezel * 1.6 / g.viewport.xy;
        let blur = vec3<f32>(
            textureSampleLevel(backdrop, samp, uv - off, 0.0).r,
            textureSampleLevel(backdrop, samp, uv - off * 1.15, 0.0).g,
            textureSampleLevel(backdrop, samp, uv - off * 1.3, 0.0).b,
        );
        let lit = aces(blur * 0.9);
        let lum = dot(lit, vec3<f32>(0.2126, 0.7152, 0.0722));
        let cap = GLASS_LUMA * (1.0 + lens * lens);
        rgb = mix(lit * min(1.0, cap / max(lum, 0.0001)), q.color.rgb, q.color.a);
        let t = (i.local.x / half.x + i.local.y / half.y) * 0.25 + 0.5;
        let sheen = 0.42 * (1.0 - smoothstep(0.0, 0.42, t)) + 0.18 * smoothstep(0.64, 1.0, t);
        rgb += vec3<f32>(sheen * 0.02 + 0.012 * exp(d / (4.0 * px)));
        a = 1.0;
        if (q.border.a < 0.99) {
            let u = (i.local.x / half.x * 0.5 + i.local.y / half.y * 0.866) / 1.366 * 0.5 + 0.5;
            rim = 2.5 * mix(mix(1.0, 0.14, smoothstep(0.0, 0.45, u)), 0.6, smoothstep(0.6, 1.0, u));
        }
    }
    let edge = clamp(d + w + 0.5, 0.0, 1.0) * min(q.border.a * rim, 1.0);
    rgb = mix(rgb, q.border.rgb, edge);
    a = (a + (1.0 - a) * edge) * inside * q.params.w;
    return vec4<f32>(rgb * a, a);
}
