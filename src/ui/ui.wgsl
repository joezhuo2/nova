struct Globals {
    viewport: vec4<f32>,
};

struct Quad {
    rect: vec4<f32>,
    color: vec4<f32>,
    border: vec4<f32>,
    params: vec4<f32>,   // radius, border width, glass, opacity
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

const GLASS_LUMA: f32 = 0.09;

fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_quad(i: VOut) -> @location(0) vec4<f32> {
    let q = quads[i.idx];
    let half = q.rect.zw * 0.5;
    let r = min(q.params.x, min(half.x, half.y));
    let c = abs(i.local) - half + r;
    let d = length(max(c, vec2<f32>(0.0))) + min(max(c.x, c.y), 0.0) - r;
    var rgb = q.color.rgb;
    var a = q.color.a;
    if (q.params.z > 0.5) {
        let blur = textureSampleLevel(backdrop, samp, i.pos.xy / g.viewport.xy, 0.0).rgb;
        let lit = aces(blur * 0.9);
        let lum = dot(lit, vec3<f32>(0.2126, 0.7152, 0.0722));
        rgb = mix(lit * min(1.0, GLASS_LUMA / max(lum, 0.0001)), q.color.rgb, q.color.a);
        a = 1.0;
    }
    let top = 1.0 - 0.65 * clamp(i.local.y / half.y * 0.5 + 0.5, 0.0, 1.0);
    let edge = clamp(d + q.params.y + 0.5, 0.0, 1.0) * q.border.a * top;
    rgb = mix(rgb, q.border.rgb, edge);
    a = (a + (1.0 - a) * edge) * clamp(0.5 - d, 0.0, 1.0) * q.params.w;
    return vec4<f32>(rgb * a, a);
}
