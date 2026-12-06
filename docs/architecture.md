# Nova: architecture

One Rust binary, one crate to start, four modules. Split into crates only if build times demand it.

```
src/
  agents/    agent model, CLI driver, transcript watcher, usage   (no GPU, unit-tested)
  scene/     camera, strand simulation, stars, nucleus, picking
  ui/        glass panels, text, text input, lists, popups, bar, prompt bar, hover card
  platform/  window chrome, tray, toasts, taskbar flash, paths    (Windows first)
  main.rs    winit event loop, app state, frame pacing
```

## Dependencies

| Need | Crate |
|---|---|
| Window and input | `winit` |
| GPU | `wgpu` |
| Maths | `glam` |
| Text shaping, rendering and editing | `glyphon` (`cosmic-text`) |
| Async processes and files | `tokio` |
| JSON | `serde`, `serde_json` |
| File watching | `notify` |
| Folder dialog | `rfd` |
| Tray | `tray-icon` |
| Toasts, taskbar flash, job objects | `windows` |
| Accessibility | `accesskit`, `accesskit_winit` |
| Icons | Phosphor icon font, drawn through the text renderer |

## Agents

**State model.** `Agent { id, parent, source: Spawned | External, folder, model, effort, mode, status, title, context_pct, tokens, started, ended, files: {path, added, removed}, steps: ring buffer, pending_permission }`. Every input, live stream or transcript file, becomes the same `AgentEvent`, so the scene and UI never care where an agent came from.

**Spawned agents.** Each is a `claude` child process in the chosen folder:

```
claude -p --input-format stream-json --output-format stream-json --verbose
       --include-partial-messages --session-id <uuid>
       --model <m> --effort <low|medium|high|xhigh|max>
       --permission-mode <auto|manual|acceptEdits|plan> --permission-prompts host --permission-prompt-tool stdio
```

These flags exist in the installed CLI (2.1.337). Stdin stays open so further messages go to the same session. Stdout is read line by line into `AgentEvent`s. Permission requests arrive on stdout and are answered on stdin; message shapes are in [spikes/1-stream-json.md](spikes/1-stream-json.md). All children sit in one Windows job object so none outlives Nova.

**Subagents.** Stream messages from a subagent carry the parent's tool-use id; the parent's Agent tool call gives the description, type and model. On disk they are `~/.claude/projects/<slug>/<session>/subagents/agent-<id>.jsonl` with a `.meta.json` holding `agentType`, `description`, `toolUseId` and `spawnDepth` (seen on this machine).

**External sessions.** `notify` watches `~/.claude/projects/`. New lines in `<session>.jsonl` are parsed with the same event mapping. A session whose file has been written recently is `working`; one that ended its turn and has been quiet is `idle`. Session ids Nova spawned are skipped so nothing shows twice. Resuming an idle external session runs `claude -p --resume <id> --fork-session ...`, which leaves the original transcript untouched.

**Per-strand numbers.**
- Context %: input plus cache tokens of the latest assistant message, over the model's window.
- Files and lines: from Edit and Write tool calls and their results.
- Steps: the last tool calls, each as tool name plus its main argument.
- Tokens and duration: from the turn result message.

**Usage (5h and 7d).** Source chosen in M0, tried in this order: rate-limit events in the stream output; a status line hook that writes its input JSON to a file Nova reads; the OAuth usage endpoint using the local Claude credentials. Whichever is used, the token is never logged or sent anywhere but Anthropic.

**Slash commands.** The session init message lists available commands and skills. Nova caches that list per folder for autocomplete.

## Scene

- **Strand simulation (CPU).** Each strand is about 48 points. Rest shape: a curve from the nucleus along its cluster direction with slow noise drift. Each frame a critically damped spring pulls points to the rest shape. Points near the cursor ray are pushed sideways with a smooth falloff. Dozens of strands cost almost nothing.
- **Strand drawing.** Points go to a vertex buffer; the vertex shader expands them into camera-facing ribbons, several filaments per strand with small offsets. Additive blend into an HDR target. Pulse position and fade are per-strand uniforms.
- **Stars.** Instanced points; the vertex shader applies the lens offset from the cursor position.
- **Post.** Bloom from a half-resolution mip chain. The same blurred chain feeds the glass panels, so glass costs no extra blur pass.
- **Camera.** Orbit with yaw, pitch and distance targets; shown values ease toward targets using frame time. Selecting a strand eases the camera toward it.
- **Picking.** Cursor distance to each strand's undisturbed curve in screen space; nearest within a threshold wins. Using the undisturbed curve means the push effect never moves a strand out from under the cursor.
- **Labels.** Tip positions are projected to screen and drawn as UI text, sorted by depth.

## UI

A small immediate-mode kit, only the widgets Nova needs: panel (glass), label, icon button, text input, eased scrolling list, popup menu, tabs. Text input wraps `cosmic-text`'s editor and handles selection, clipboard and IME events from `winit`. Every widget also emits an AccessKit node, and all actions are reachable by keyboard.

## Frame pacing

- Interaction or working agents: display refresh rate.
- Nothing moving but ambient drift: about 15 fps.
- Minimised, hidden to tray or fully occluded: no frames; agent events still update state and can raise toasts.

## Storage

`%APPDATA%/nova/config.toml`: defaults for model, effort and mode, recent folders, alert toggles, window geometry. Scratch directories for folderless agents live under `%LOCALAPPDATA%/nova/scratch/`. Nova keeps no session data of its own; on launch it rebuilds strands from Claude's transcripts for sessions still running or ended in the last 10 minutes.

## Tests

- `agents/`: recorded stream and transcript fixtures replayed into the state model, asserting status, context %, file counts and subagent parenting.
- `scene/`: picking and spring maths as plain unit tests.
- Rendering and UI are checked by running the app.
