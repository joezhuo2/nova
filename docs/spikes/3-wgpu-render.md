# Spike 3 and M1: wgpu window, HDR, bloom, strands

Result: **yes** for the look, **no** for the RAM estimate.

The M1 renderer is the spike: `src/scene/render.rs`, `scene.wgsl`, `post.wgsl`. Rgba16Float HDR target, additive stars, nucleus and strands (7 filaments, expanded to ribbons in the vertex shader from a storage buffer), 6-level half-resolution bloom (13-tap down, tent up), ACES tonemap into an sRGB swap chain.

Run: `nova --stats [--strands N] [--idle]`. `WGPU_BACKEND` and `WGPU_POWER_PREF` override the defaults (DX12, low power).

## Measured (2026-12-06, release build, 2586x1671 window, 240 Hz panel, Radeon 890M iGPU, 24 threads)

| Case | Frame rate | CPU per frame | Process CPU | Working set / private |
|---|---|---|---|---|
| 30 strands, ~60% working | 240 fps (refresh) | 0.7-1.0 ms | 0.8% of machine | 339 / 302 MB |
| 30 strands, all idle (ambient) | 15 fps | 1.2 ms | 0.01% | 322 / 294 MB |
| Bare wgpu window, clear only (`examples/baseline.rs`) | refresh | - | - | 318 / 279 MB |

- CPU and frame pacing beat the 1-3% estimate.
- RAM misses the 50-120 MB estimate by about 3x, but the bare baseline shows almost all of it is the DX12 driver stack, not Nova: the whole scene adds about 20 MB. Vulkan and the RTX 5060 dGPU were no better (284-501 MB private). Shrinking the window did not lower it.
- Left as a known gap: check which DX12 shader compiler wgpu loads, and try the GL backend, before M6. If nothing moves it, the estimate in risks.md is wrong rather than the app.

## Look

Matches the design: near-black space, one-to-two pixel stars with a cursor lens, white-hot nucleus with orange bloom, filament bundles that converge at the root and fan out toward the tip. Sonnet blue and Haiku white are distinguishable but close at a glance; revisit with labels in M4.

## Not in M1

Picking, tip labels, alert glow, subagent branches, fade and nucleus usage hue (M3-M5, as planned). Nucleus breathing follows the working count.
