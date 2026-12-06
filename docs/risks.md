# Nova: risks

Ordered by how much each could change the plan.

| # | Risk | Why it matters | Mitigation |
|---|---|---|---|
| 1 | Custom wgpu UI is the largest cost | Text input (selection, clipboard, IME), scrolling lists, popups and accessibility all have to be built. Estimated 3-4x the work of a webview UI. | Smallest possible widget set; `cosmic-text` editor for input; decision gate at M3 to fall back to egui on wgpu. |
| 2 | Stream-json control messages are thinly documented | Answering permission prompts and changing model or mode mid-session depend on them. | Spike in M0. Fallbacks: a permission-prompt MCP tool; apply model and mode changes by resuming the session. |
| 3 | No official source for 5h and 7d usage | The bottom bar and nucleus colour depend on it. | Spike in M0 across three sources. If none is reliable, show `--` and keep everything else working. |
| 4 | Transcript format is internal to Claude Code | External-session parsing can break on a CLI update. | Tolerant parser that skips unknown lines; fixtures per CLI version; show the strand with fewer details instead of failing. |
| 5 | Running versus idle detection for external sessions is a guess | A wrong `idle` would offer resume on a live session. | Resume always forks the session, so the original is never written by two processes. |
| 6 | Cursor push fights hovering | A strand that moves away is hard to hover or click. | Pick against the undisturbed curve; keep the push small; highlight the picked strand. |
| 7 | Legibility in full 3D | Labels overlap, far strands hide, Opus orange sits close to the nucleus colour and Haiku white close to the stars. | Depth-faded labels, hover highlight, model name in text, camera eases to the selected strand. Revisit the palette at M1 if two tiers are hard to tell apart. |
| 8 | RAM above estimate | Measured at M1: CPU under 1%, but about 300 MB RAM, nearly all of it the DX12 driver baseline ([spikes/3-wgpu-render.md](spikes/3-wgpu-render.md)). | Check the shader compiler and GL backend before M6; otherwise revise the estimate. |
| 9 | Orphaned `claude` processes on Windows | Children can outlive a crashed parent and keep spending usage. | One job object with kill-on-close for all children. |
| 10 | Many parallel agents drain the 5h limit quickly | Launching is one click. | Usage is always visible and the nucleus changes colour. A concurrency cap is left out for now. |
| 11 | Permission handling is a trust boundary | A click approves real file and shell actions. | Show each request verbatim; never approve automatically; Manual is the default mode; no bypass mode in the picker. |
| 12 | Frameless window quirks | Resize borders, snap layouts and DPI changes need manual handling with `winit`. | Handled in M6 with `drag_window` and `drag_resize_window`; snap layouts on hover over maximise are not built. |

## Settled in M0

- Permission request and response shapes: [spikes/1-stream-json.md](spikes/1-stream-json.md).
- Model and mode change inside a running session; effort change is accepted but unverified.
- Usage source: `rate_limit_event` in the stream, [spikes/2-usage.md](spikes/2-usage.md).
- Live-session registry exists at `~/.claude/sessions/<pid>.json`: [spikes/4-external-sessions.md](spikes/4-external-sessions.md).
- HDR, bloom and the strand look: the M1 renderer.
