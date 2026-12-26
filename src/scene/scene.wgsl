struct Globals {
    view_proj: mat4x4<f32>,
    cam_right: vec4<f32>, // xyz, then the share of light a crowded strand keeps at its root (the square root of it at the tip)
    cam_up: vec4<f32>,
    viewport: vec4<f32>, // width px, height px, scale factor, time
    cursor: vec4<f32>,   // lens x px, y px, strength 0..1, pieces drawn between two strand points
    misc: vec4<f32>,     // nucleus breath, flare, 5h usage, filaments per strand
    fade: vec4<f32>,
};

struct Dot {
    pos: vec4<f32>,
    light: vec4<f32>,
};

struct Link {
    a: vec4<f32>,
    b: vec4<f32>,
};

struct Strand {
    color: vec4<f32>,  // linear rgb, intensity
    params: vec4<f32>, // pulse position (<0 none), width px, filament spread, seed
    alert: vec4<f32>,  // linear rgb of the tip glow, strength (0 none)
    normal: vec4<f32>, // fixed unit normal of the strand's direction
    fork: vec4<f32>,   // parent strand index (<0 none), position along the parent, unused, unused
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> stars: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> strands: array<Strand>;
@group(0) @binding(4) var<storage, read> dots: array<Dot>;
@group(0) @binding(5) var<storage, read> links: array<Link>;

const PTS: u32 = 48u;
const OFFSCREEN = vec4<f32>(2.0, 2.0, 2.0, 1.0);

fn to_px(c: vec4<f32>) -> vec2<f32> {
    let n = c.xy / c.w;
    return vec2<f32>((n.x * 0.5 + 0.5) * g.viewport.x, (0.5 - n.y * 0.5) * g.viewport.y);
}

fn px_to_ndc(d: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(d.x * 2.0 / g.viewport.x, -d.y * 2.0 / g.viewport.y);
}

fn quad_corner(vi: u32) -> vec2<f32> {
    var c = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0));
    return c[vi];
}

struct StarOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) b: f32,
};

@vertex
fn vs_star(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> StarOut {
    let s = stars[ii];
    var o: StarOut;
    var clip = g.view_proj * vec4<f32>(s.xyz, 1.0);
    if (clip.w <= 0.0) {
        o.pos = OFFSCREEN;
        return o;
    }
    let scale = g.viewport.z;
    var lens = vec2<f32>(0.0);
    if (g.cursor.z > 0.001) {
        let d = to_px(clip) - g.cursor.xy;
        let dist = length(d);
        let r = 120.0 * scale;
        lens = d / max(dist, 0.001) * (0.25 * r * g.cursor.z) * exp(-(dist * dist) / (r * r));
    }
    let c = quad_corner(vi);
    let size = (0.7 + s.w * 1.1) * scale;
    clip = vec4<f32>(clip.xy + px_to_ndc(lens + c * size) * clip.w, clip.zw);
    o.pos = clip;
    o.uv = c;
    let seed = fract(sin(f32(ii) * 12.9898) * 43758.547);
    let period = 9.0 + 14.0 * seed;
    let t = fract(g.viewport.w / period + fract(seed * 97.0)) * period;
    let blink = smoothstep(0.0, 0.35, t) * (1.0 - smoothstep(0.45, 1.0, t));
    o.b = s.w * (1.0 - 0.95 * blink * g.cam_up.w);
    return o;
}

@fragment
fn fs_star(i: StarOut) -> @location(0) vec4<f32> {
    let a = exp(-dot(i.uv, i.uv) * 2.5);
    return vec4<f32>(vec3<f32>(0.86, 0.9, 1.0) * i.b * a * 1.3, 1.0);
}

struct NucleusOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

const NUCLEUS_QUAD: f32 = 3.0;

@vertex
fn vs_nucleus(@builtin(vertex_index) vi: u32) -> NucleusOut {
    let c = quad_corner(vi);
    let w = (g.cam_right.xyz * c.x + g.cam_up.xyz * c.y) * NUCLEUS_QUAD;
    var o: NucleusOut;
    o.pos = g.view_proj * vec4<f32>(w, 1.0);
    o.uv = c;
    return o;
}

@fragment
fn fs_nucleus(i: NucleusOut) -> @location(0) vec4<f32> {
    let flare = g.misc.y;
    let r = length(i.uv) / (1.0 + 0.35 * flare);
    let breath = 1.0 + 0.12 * sin(g.misc.x * 6.2831853);
    let orange = mix(vec3<f32>(1.0, 0.195, 0.010), vec3<f32>(1.0, 0.04, 0.008), g.misc.z);
    let hot = exp(-pow(r / 0.07, 2.0)) * 9.0;
    let body = exp(-pow(r / 0.16, 2.0)) * 2.2;
    let halo = exp(-r / 0.12) * 0.6 * breath * (1.0 - smoothstep(0.7, 1.0, r));
    let col = (vec3<f32>(1.0, 0.93, 0.82) * hot + orange * (body + halo)) * (1.0 + 0.8 * flare);
    return vec4<f32>(col * g.fade.x, 1.0);
}

struct NoteOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) col: vec3<f32>,
};

const NOTE_QUAD: f32 = 5.0;

@vertex
fn vs_note(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> NoteOut {
    let d = dots[ii];
    var o: NoteOut;
    var clip = g.view_proj * vec4<f32>(d.pos.xyz, 1.0);
    if (clip.w <= 0.15 || d.light.w <= 0.002) {
        o.pos = OFFSCREEN;
        return o;
    }
    let scale = g.viewport.z;
    let real = d.pos.w * 1.2071 * g.viewport.y / clip.w;
    let px = clamp(real, 1.15 * scale, 11.0 * scale);
    let c = quad_corner(vi);
    clip = vec4<f32>(clip.xy + px_to_ndc(c * px * NOTE_QUAD) * clip.w, clip.zw);
    o.pos = clip;
    o.uv = c;
    let far = mix(0.4, 1.0, clamp(real / (1.15 * scale), 0.0, 1.0));
    let near = smoothstep(0.15, 1.2, clip.w);
    let close = mix(1.0, 0.42, smoothstep(3.0, 12.0, px / scale));
    o.col = d.light.rgb * d.light.w * far * near * close * g.fade.y;
    return o;
}

@fragment
fn fs_note(i: NoteOut) -> @location(0) vec4<f32> {
    let r = length(i.uv) * NOTE_QUAD;
    let core = exp(-r * r * 1.1);
    let halo = exp(-r * 1.15) * 0.16 * (1.0 - smoothstep(3.6, NOTE_QUAD, r));
    let heart = exp(-r * r * 3.2) * dot(i.col, vec3<f32>(0.22));
    return vec4<f32>(i.col * (core * 1.5 + halo) + vec3<f32>(heart), 1.0);
}

struct LinkOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) across: f32,
    @location(1) along: f32,
    @location(2) glow: f32,
};

@vertex
fn vs_link(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> LinkOut {
    let l = links[ii];
    var o: LinkOut;
    let near = 0.2;
    var a = g.view_proj * vec4<f32>(l.a.xyz, 1.0);
    var b = g.view_proj * vec4<f32>(l.b.xyz, 1.0);
    if ((a.w < near && b.w < near) || l.a.w <= 0.002) {
        o.pos = OFFSCREEN;
        return o;
    }
    var ta = 0.0;
    var tb = 1.0;
    if (a.w < near) {
        ta = (near - a.w) / (b.w - a.w);
    }
    if (b.w < near) {
        tb = (near - a.w) / (b.w - a.w);
    }
    let a0 = mix(a, b, ta);
    let b0 = mix(a, b, tb);
    let c = quad_corner(vi);
    let d = to_px(b0) - to_px(a0);
    let n = vec2<f32>(-d.y, d.x) / max(length(d), 0.001);
    let end = c.x > 0.0;
    var clip = a0;
    if (end) {
        clip = b0;
    }
    let half = (l.b.w * 0.5 + 0.8) * g.viewport.z;
    clip = vec4<f32>(clip.xy + px_to_ndc(n * c.y * half) * clip.w, clip.zw);
    o.pos = clip;
    o.across = c.y * half;
    o.along = select(ta, tb, end);
    o.glow = l.a.w * g.fade.y;
    return o;
}

@fragment
fn fs_link(i: LinkOut) -> @location(0) vec4<f32> {
    let edge = 1.0 - smoothstep(0.3, 1.0, abs(i.across) / max(g.viewport.z * 1.3, 0.5));
    let ends = smoothstep(0.0, 0.18, i.along) * (1.0 - smoothstep(0.82, 1.0, i.along));
    return vec4<f32>(vec3<f32>(0.36, 0.45, 0.8) * i.glow * edge * (0.35 + 0.65 * ends), 1.0);
}

struct StrandOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) col: vec3<f32>,
    @location(1) across: f32,
};

@vertex
fn vs_strand(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> StrandOut {
    let side = f32(vi % 2u) * 2.0 - 1.0;
    let fil = u32(g.misc.w);
    let s = ii / fil;
    let f = ii % fil;
    let st = strands[s];
    let pieces = u32(g.cursor.w);
    let j = vi / 2u;
    let i = j / pieces;
    let u = f32(j % pieces) / f32(pieces);
    let base = s * PTS;
    let p0 = points[base + max(i, 1u) - 1u].xyz;
    let p1 = points[base + i].xyz;
    let p2 = points[base + min(i + 1u, PTS - 1u)].xyz;
    let p3 = points[base + min(i + 2u, PTS - 1u)].xyz;
    // a Catmull-Rom curve through the simulated points, so a bend seen close up is not straight pieces
    let ca = 2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3;
    let cb = 3.0 * (p1 - p2) + p3 - p0;
    let p = p1 + 0.5 * u * ((p2 - p0) + u * (ca + u * cb));
    let tan = normalize((p2 - p0) + u * (2.0 * ca + 3.0 * u * cb) + vec3<f32>(1e-6));
    let t = f32(j) / f32((PTS - 1u) * pieces);
    var ps = st;
    var k = 1.0;
    var emerge = 1.0;
    if (st.fork.x >= 0.0) {
        ps = strands[u32(st.fork.x)];
        k = smoothstep(0.0, 0.4, t);
        emerge = smoothstep(0.0, 0.15, t);
    }
    let tf = st.fork.y;

    let b = normalize(cross(tan, ps.normal.xyz));
    let n = cross(b, tan);
    let ff = f32(f);
    let phase = ff * 2.39996 + ps.params.w;
    let wob = 0.65 + 0.35 * sin(t * 9.0 + g.viewport.w * 0.5 + ff * 1.7);
    let wob_f = 0.65 + 0.35 * sin(tf * 9.0 + g.viewport.w * 0.5 + ff * 1.7);
    let own = st.params.z * smoothstep(0.0, 0.3, t) * (0.5 + t) * wob;
    let spread_f = ps.params.z * smoothstep(0.0, 0.3, tf) * (0.5 + tf) * wob_f;
    let spread = select(mix(spread_f, own, k), 0.0, f == 0u);
    let w = p + (n * cos(phase) + b * sin(phase)) * spread;

    var o: StrandOut;
    var clip = g.view_proj * vec4<f32>(w, 1.0);
    let ahead = g.view_proj * vec4<f32>(w + tan * 0.05, 1.0);
    if (clip.w <= 0.01 || ahead.w <= 0.01) {
        o.pos = OFFSCREEN;
        return o;
    }
    let sd = normalize(to_px(ahead) - to_px(clip) + vec2<f32>(1e-5, 0.0));
    let perp = vec2<f32>(-sd.y, sd.x);
    let hw = mix(ps.params.y, st.params.y, k) * g.viewport.z * 0.5 + 1.0;
    clip = vec4<f32>(clip.xy + px_to_ndc(perp * side * hw) * clip.w, clip.zw);

    // the side filaments share the light six of them give, so a strand drawn with fewer is as bright
    let shade = select(3.0 / f32(fil - 1u), 1.0, f == 0u);
    var lum = (1.0 - 0.5 * t) * (1.0 - smoothstep(0.8, 1.0, t)) * shade;
    if (st.params.x >= 0.0) {
        let d = (t - st.params.x) / 0.05;
        lum += 5.0 * exp(-d * d);
    }
    let lum_f = (1.0 - 0.5 * tf) * (1.0 - smoothstep(0.8, 1.0, tf)) * shade;
    o.pos = clip;
    let tip = (t - 0.93) / 0.05;
    let crowd = g.cam_right.w;
    let root = select(mix(crowd, sqrt(crowd), smoothstep(0.3, 1.0, t)), 1.0, st.fork.x >= 0.0);
    o.col = mix(ps.color.rgb * ps.color.a * lum_f, st.color.rgb * st.color.a * lum, k) * emerge * root + st.alert.rgb * (st.alert.a * 7.0 * exp(-tip * tip));
    o.across = side;
    return o;
}

@fragment
fn fs_strand(i: StrandOut) -> @location(0) vec4<f32> {
    let a = 1.0 - smoothstep(0.3, 1.0, abs(i.across));
    return vec4<f32>(i.col * a * g.fade.x, 1.0);
}
