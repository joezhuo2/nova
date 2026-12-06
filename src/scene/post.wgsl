struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> VOut {
    let x = f32((vi << 1u) & 2u);
    let y = f32(vi & 2u);
    var o: VOut;
    o.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    o.uv = vec2<f32>(x, y);
    return o;
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var bloom: texture_2d<f32>;

fn tap(uv: vec2<f32>, ts: vec2<f32>, x: f32, y: f32) -> vec3<f32> {
    return textureSample(src, samp, uv + vec2<f32>(x, y) * ts).rgb;
}

fn down13(uv: vec2<f32>) -> vec3<f32> {
    let ts = 1.0 / vec2<f32>(textureDimensions(src));
    let corners = tap(uv, ts, -2.0, 2.0) + tap(uv, ts, 2.0, 2.0) + tap(uv, ts, -2.0, -2.0) + tap(uv, ts, 2.0, -2.0);
    let edges = tap(uv, ts, 0.0, 2.0) + tap(uv, ts, -2.0, 0.0) + tap(uv, ts, 2.0, 0.0) + tap(uv, ts, 0.0, -2.0);
    let inner = tap(uv, ts, -1.0, 1.0) + tap(uv, ts, 1.0, 1.0) + tap(uv, ts, -1.0, -1.0) + tap(uv, ts, 1.0, -1.0);
    return tap(uv, ts, 0.0, 0.0) * 0.125 + corners * 0.03125 + edges * 0.0625 + inner * 0.125;
}

@fragment
fn fs_down_first(i: VOut) -> @location(0) vec4<f32> {
    let c = down13(i.uv);
    let br = max(c.r, max(c.g, c.b));
    return vec4<f32>(c * smoothstep(0.35, 1.2, br), 1.0);
}

@fragment
fn fs_down(i: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(down13(i.uv), 1.0);
}

@fragment
fn fs_up(i: VOut) -> @location(0) vec4<f32> {
    let ts = 1.0 / vec2<f32>(textureDimensions(src));
    let uv = i.uv;
    var s = tap(uv, ts, 0.0, 0.0) * 4.0;
    s += (tap(uv, ts, 0.0, -1.0) + tap(uv, ts, -1.0, 0.0) + tap(uv, ts, 1.0, 0.0) + tap(uv, ts, 0.0, 1.0)) * 2.0;
    s += tap(uv, ts, -1.0, -1.0) + tap(uv, ts, 1.0, -1.0) + tap(uv, ts, -1.0, 1.0) + tap(uv, ts, 1.0, 1.0);
    return vec4<f32>(s / 16.0, 1.0);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_composite(i: VOut) -> @location(0) vec4<f32> {
    let hdr = textureSample(src, samp, i.uv).rgb;
    let glow = textureSample(bloom, samp, i.uv).rgb;
    return vec4<f32>(aces(hdr + glow * 0.22), 1.0);
}
