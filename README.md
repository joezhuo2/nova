<p align="center">
  <img src="assets/banner.webp" alt="Nova">
</p>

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
  <a href="#performance">Performance</a> •
  <a href="#privacy">Privacy</a> •
  <a href="#project-layout">Layout</a>
</p>

> Nova is a native Windows app for working with Claude Code, built to replace
> the desktop app and the terminal with something easier to navigate and more
> quality-of-life features. Every agent is a strand of light leaving an orange
> nucleus: launch agents, watch them work, answer permission requests and
> resume sessions, all from one window.

<p align="center">
  <img src="assets/demo.webp" alt="Nova demo: orbiting the strands, answering a permission request, and reading a chat with its tool calls and files" width="720">
</p>

<p align="center">
  <img src="assets/constellation.webp" alt="Strands for twelve agents in four project folders" width="32%">
  <img src="assets/card.webp" alt="A strand's card with a permission request and Allow and Deny buttons" width="32%">
  <img src="assets/chat.webp" alt="A chat showing a Markdown message with a code block and a table" width="32%">
</p>

<p align="center"><sub>The demo and screenshots show placeholder agents from <code>nova --demo</code>.</sub></p>

> [!IMPORTANT]
> Nova drives the Claude Code CLI. Install it and sign in before you start Nova.

## Install

Get the latest installer from
[Releases](https://github.com/joezhuo2/nova/releases/latest).

- Run the installer, then open Nova from the Start menu.
- Nova adds a tray icon.

> [!IMPORTANT]
> Closing the window does not quit Nova. It hides to the tray and agents keep
> running. Click the tray icon to bring it back, or right-click it and pick
> Quit. Nova tells you this once, the first time you close it.

> [!NOTE]
> Nova is Windows only for now. The OS-specific code sits behind one module.

## What you see

- **Strands**: each agent is one strand leaving the nucleus. Colour shows the
  model (Fable gold, Opus orange, Sonnet pale blue, Haiku ice white, grey if
  unknown), and length shows how much of the context window is used. Settings >
  General has a colour row for each model in the model list.
- **Activity**: a bright pulse runs along the strand on each tool call.
- **Tip label**: a short title and a status: `working`, `waiting`,
  `needs permission`, `done` or `error`. The tip glows amber when the agent
  needs you, and red on an error.
- **Grouping**: a subagent is a thinner strand branching off its parent.
  Strands from the same project folder cluster together under a faint label.
- **Lifetime**: a finished strand dims and fades away after about 10 minutes.
- **Nucleus**: pulses with total activity, shifts toward red as the 5h limit
  fills, and flares when you launch an agent.
- **Cursor**: stars lens around it, and strands bend away from it.

## What you can do

### Launch agents

- Click the nucleus to open the prompt bar, then press Enter to launch. Press
  `/` to open it with slash command and skill autocomplete.
- The bottom bar sets folder, model, effort and permission mode (Auto, Manual,
  Accept Edits or Plan).
- Pick a folder with the native folder dialog or the recent list. With no
  folder, the agent runs in its own scratch directory.
- Settings > Providers turns on Codex, opencode, Kiro, GitHub Copilot, Gemini
  and Qwen. Each runs through its own CLI and sign-in, and its models join the
  model list, where you can rename and reorder them and switch each one on or
  off. Hold `Shift` on a move button to send a model to the top or the bottom.
  A provider whose CLI is missing has a Download button, and Settings >
  Accounts has a sign-in row for each provider CLI that is installed.

### Inspect and talk

- Hover a strand for its card: model, effort, folder, status, context, tokens,
  duration, files changed with lines added and removed, and the latest message.
- Permission requests appear on the card with Allow and Deny.
- Click a strand to send that agent a message. Expand the bar for Messages,
  Tool calls and Files.
- A reply appears as Claude writes it. Rest the cursor on a message to see how
  long ago it was sent.
- Settings > Launch has Thinking lines, which shows a summary of an agent's
  thinking in its chat.
- **Remote control** in a chat's ⋯ menu lets you continue the chat from the
  Claude app or claude.ai/code. The link is copied when it turns on. `Alt+R`
  turns it on or off for the open chat.
- Agent messages are drawn from their Markdown: headings, bold, italic, lists,
  tables and inline code. A code block gets its own card with a copy button.
  LaTeX maths is shown as one line of Unicode, so `\frac{a}{b}` reads `a/b`.
- Pin a chat with its pin button or `Ctrl+P` to keep it open while you open
  others. Drag a chat by its title, and drag its edges to resize it; dragging
  the top or bottom edge of a collapsed chat opens its history. Click a chat
  to type in it, and press `Esc` to close it.
- Rest the cursor on the status icon, the pin or the chevron of a chat for a
  tooltip.
- A collapsed chat shows one line for the current step. Settings > General
  picks what it shows: the task in progress, the latest tool, file, words or
  error, or nothing.
- Drop files on the window, or paste copied files or a screenshot with
  `Ctrl+V`, to put their paths in the message box. While you hold files over
  the window, a dashed box marks the chat they will land in; with no chat
  open, the prompt bar opens for them. A pasted image is saved as a PNG first.
- In the message box, `Shift+Enter` starts a new line and continues a `- ` or
  `* ` list. `Up` in an empty box brings back your last prompt, also after a
  restart. Double-click a word in a card to select it, and keep dragging to
  select word by word.
- The session list (`Ctrl+B`) closes when you click elsewhere. Pin it to keep
  it open, and rest the cursor on a session for its status, model and folder.
  Like a chat, it moves by its header, resizes from its edges and folds with
  its chevron.

### External sessions

- Claude Code sessions started in a terminal show up as strands, read-only
  while they run.
- Once idle, send a message to resume one inside Nova. A message sent while it is
  still busy is queued and sent once it is idle.

> [!NOTE]
> Resuming forks the session. The original transcript is left untouched.

### Alerts

- Windows toast and taskbar flash for `needs permission` and `finished`. Click
  a toast to focus that strand.
- Untick **Notifications** in the tray menu to turn them off.

### Usage and tray

- The bottom bar shows the 5h and 7d usage with time to reset. Each turns
  frost blue past 60%, pale orange past 75% and red past 90%.
- Close hides Nova to the tray, and agents keep running. Quit asks first if
  agents are running.
- Opening Nova again while it runs shows the window that is already open.
- `Ctrl+Alt+N` shows or hides Nova from anywhere in Windows.
- Right-click the tray icon to update Nova:
  - **Up to date** checks GitHub for a new release. **Update found** downloads
    the installer, closes Nova and installs it.
  - **Auto update** checks for a new release each time Nova starts.
  - **Launch at login** starts Nova in the tray when you sign in to Windows.
- The tray menu also has five ticked settings:
  - **Reduce motion** holds the strands still and drops the decorative
    animation. It follows the Windows animation setting until you change it.
  - **Adaptive frame rate** draws at 60 fps while agents work and 15 fps while
    nothing moves. Untick it to always draw at the display rate.
  - **Notifications** shows a toast and flashes the taskbar when an agent
    needs permission or finishes.
  - **Alert sound** plays the Windows sound with each toast.
  - **Hover tooltips** shows the card when you point at a strand.
- Nova follows the Windows text size and contrast theme settings.

> [!TIP]
> Usage numbers refresh while an agent launched from Nova is running.

## Controls and shortcuts

| Action | Input |
|---|---|
| Orbit | Drag, or arrow keys |
| Zoom | Scroll, or `+` and `-` |
| Open prompt bar | Click the nucleus, start typing, or `/` |
| Open a strand | Click it, or Tab to select and Enter |
| Cycle strands | `Tab` and `Shift+Tab` |
| Expand the bar | Chevron, or `Tab` |
| Messages, Tool calls, Files, Diff, Terminal | `Ctrl+1` to `Ctrl+5` |
| Next or previous tab | `Ctrl+Tab`, `Ctrl+Shift+Tab` |
| Send | `Enter` |
| Pin or unpin the chat | `Ctrl+P` |
| Close the chat | `Esc`, or click outside it unless it is pinned |
| Allow a permission | `Ctrl+Y` |
| Deny a permission | `Ctrl+N` |
| Stop a working agent | `Ctrl+.` |
| Export the chat's transcript | `Ctrl+E` |
| Remote control on or off | `Alt+R` |
| Session list | `Ctrl+B` |
| Background tasks | `Ctrl+J` |
| Settings | `Ctrl+,` |
| Move the window | Drag the top strip, away from strands |
| Show or hide Nova | `Ctrl+Alt+N`, from any app |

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
| `--hidden` | Start in the tray with no window |
| `--demo` | Show placeholder agents instead of your sessions |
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

- **Launched agents**: each is a `claude` child process using stream-json.
  Messages and permission answers go in on stdin; events and permission
  requests come out on stdout.
- **Lifetime**: every child sits in one Windows job object, so none outlives
  Nova.
- **External sessions**: Nova reads Claude's session registry and transcripts
  once a second, using the same event model as launched agents.
- **Rendering**: wgpu with HDR bloom and an adaptive frame rate: the display
  rate while you interact, 60 fps while agents work, 15 fps when nothing
  moves and nothing at all while minimised or hidden.

## Performance

Nova is built to stay out of the way while agents run. These numbers are from
v0.1.1 on a laptop with a Radeon 890M integrated GPU, in a 2560x1600 window
with 8 agents working:

| State | Frame rate | GPU | CPU | Memory |
|---|---|---|---|---|
| Agents working | 60 fps | 11 to 15% | 0.3% | 193 MB |
| Nothing moving | 15 fps | 3 to 4% | 0.1% | 194 MB |
| You move the mouse or type | Display rate (126 fps here) | 24% | | |
| Minimised or in the tray | Nothing drawn | | | |

CPU is the share of all cores, and memory is the private working set.

- **Frame pacing**: Nova draws only as often as the scene needs. Before this,
  the same scene ran at about 460 fps and used 83% of the GPU.
- **Memory**: the renderer asks the GPU allocator for small memory blocks,
  which cut about 100 MB.
- **Measure it yourself**: `nova --stats --strands 8` prints frames per second
  and CPU time per frame each second.

## Privacy

- Nova keeps no session data of its own. On launch it rebuilds strands from
  Claude's transcripts.
- Tokens are never logged or sent anywhere but Anthropic, and the session
  `.key` files are never read.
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
