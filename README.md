<h1 align="center">Nova</h1>

<p align="center">
  <a href="https://github.com/joezhuo2/nova/releases/latest"><img src="https://img.shields.io/github/v/release/joezhuo2/nova?logo=github&color=orange" alt="release"></a>
  <a href="https://github.com/joezhuo2/nova/releases"><img src="https://img.shields.io/github/downloads/joezhuo2/nova/total?logo=github&color=blue" alt="downloads"></a>
  <img src="https://img.shields.io/badge/platform-Windows-lightgrey" alt="platform: Windows">
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-wgpu-DEA584?logo=rust&logoColor=white" alt="Rust, wgpu"></a>
</p>

<p align="center">
  <a href="#install">Install</a> •
  <a href="#what-you-see">What you see</a> •
  <a href="#what-you-can-do">What you can do</a> •
  <a href="#controls-and-shortcuts">Controls</a> •
  <a href="#command-line">Command line</a> •
  <a href="#how-it-works">How it works</a> •
  <a href="#privacy">Privacy</a> •
  <a href="#project-layout">Layout</a>
</p>

> Nova is a native Windows app that shows every Claude Code agent as a strand
> of light leaving an orange nucleus. Watch agents work, launch new ones,
> answer their permission requests and resume idle sessions, all from one
> window.

> [!IMPORTANT]
> Nova drives the Claude Code CLI. Install it and sign in before you start Nova.

## Install

Get the latest installer from
[Releases](https://github.com/joezhuo2/nova/releases/latest).

- Run the installer.
- Open Nova from the Start menu.
- Nova adds a tray icon.

> [!NOTE]
> Nova is Windows only for now. The OS-specific code sits behind one module.

## What you see

- Each agent is one strand leaving the nucleus.
- Colour shows the model: Fable gold, Opus orange, Sonnet pale blue, Haiku ice white.
- Grey means the model is unknown.
- Length shows how much of the context window is used.
- A bright pulse runs along the strand on each tool call.
- The tip label shows a short title and a status.
- Statuses are `working`, `waiting`, `needs permission`, `done` and `error`.
- The tip glows amber when the agent needs you, and red on an error.
- A subagent is a thinner strand branching off its parent.
- Strands from the same project folder cluster together, with a faint label.
- A finished strand dims and fades away after about 10 minutes.
- The nucleus pulses with total activity.
- The nucleus shifts toward red as the 5h limit fills.
- The nucleus flares when you launch an agent.
- Stars lens around the cursor, and strands bend away from it.

## What you can do

### Launch agents

- Click the nucleus to open the prompt bar, then press Enter to launch.
- Press `/` to open the bar with slash command and skill autocomplete.
- The bottom bar sets folder, model, effort and permission mode.
- Pick a folder with the native folder dialog or the recent list.
- With no folder, the agent runs in its own scratch directory.
- Modes are Auto, Manual, Accept Edits and Plan.

### Inspect and talk

- Hover a strand for its card.
- The card shows model, effort, folder, status, context and tokens.
- It also shows duration, files changed with lines added and removed, and the last five steps.
- Click a strand to send that agent a message.
- Expand the bar for Messages, Tool calls and Files.
- Permission requests appear on the card with Allow and Deny.

### External sessions

- Claude Code sessions started in a terminal show up as strands.
- They are read-only while they run.
- Once idle, send a message to resume one inside Nova.

> [!NOTE]
> Resuming forks the session. The original transcript is left untouched.

### Alerts

- Windows toast and taskbar flash for `needs permission` and `finished`.
- Click a toast to focus that strand.
- Turn each kind off in the settings file.

### Usage and tray

- The bottom bar shows the 5h and 7d usage with time to reset.
- Close hides Nova to the tray, and agents keep running.
- Quit asks first if agents are running.

> [!TIP]
> Usage numbers refresh while an agent launched from Nova is running.

## Controls and shortcuts

| Action | Input |
|---|---|
| Orbit | Drag, or arrow keys |
| Zoom | Scroll, or `+` and `-` |
| Open prompt bar | Click the nucleus, or `/` |
| Open a strand | Click it, or Tab to select and Enter |
| Cycle strands | `Tab` and `Shift+Tab` |
| Expand the bar | Chevron, or `Tab` |
| Send | `Enter` |
| Close the bar | `Esc` |
| Move the window | Drag the top strip |

## Build from source

Requirements: stable Rust (edition 2024, Rust 1.85 or later).

```bash
git clone https://github.com/joezhuo2/nova.git
cd nova
cargo build --release
```

The binary is `target/release/nova.exe`.

## Command line

| Flag | Effect |
|---|---|
| `--stats` | Print frames per second and CPU per frame each second |
| `--strands N` | Show N fake strands (default 30) |
| `--idle` | Fake strands rest instead of working |
| `--agents` | Print live agent state with no window |

`--agents` takes these options:

| Option | Effect |
|---|---|
| `--prompt <text>` | Launch an agent with this prompt |
| `--cwd <dir>` | Folder to run in |
| `--model <m>` | Model |
| `--effort <e>` | Effort level |
| `--mode <m>` | Permission mode |

```bash
nova --agents --prompt "list the files here" --cwd . --model sonnet --mode plan
```

## How it works

- Each launched agent is a `claude` child process using stream-json.
- Messages go in on stdin, events come out on stdout.
- Permission requests come back on stdout and are answered on stdin.
- Every child sits in one Windows job object, so none outlives Nova.
- Nova reads Claude's session registry and transcripts once a second.
- External sessions use the same event model as launched agents.
- Rendering uses wgpu with HDR bloom and an adaptive frame rate.
- The frame rate is about 15 fps when nothing moves.
- Nothing is drawn while Nova is minimised or hidden.

## Privacy

- Nova keeps no session data of its own.
- On launch it rebuilds strands from Claude's transcripts.
- Tokens are never logged or sent anywhere but Anthropic.
- The session `.key` files are never read.
- Settings live in `%APPDATA%/nova/config.toml`.

## Project layout

```
src/
  agents/    agent model, CLI driver, transcript watcher, usage
  scene/     camera, strand simulation, stars, nucleus, picking
  ui/        glass panels, text, lists, popups, bars, hover card
  platform/  window chrome, tray, toasts, taskbar flash, paths
  main.rs    event loop, app state, frame pacing
docs/        design, architecture, milestones
```
