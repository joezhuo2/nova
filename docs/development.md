# Development

## Build from source

Requirements: stable Rust (edition 2024, Rust 1.85 or later).

```bash
git clone https://github.com/joezhuo2/nova.git
cd nova
cargo build --release
```

The binary is `target/release/nova.exe`, or `target/release/nova` on macOS and
Linux. On Linux the build needs a C toolchain (`sudo apt install
build-essential`); no other development packages.

## Command line

| Flag | Effect |
|---|---|
| `--stats` | Print frames per second and CPU per frame each second |
| `--hidden` | Start in the tray with no window |
| `--demo` | Show placeholder agents instead of your sessions |
| `--strands N` | Show N fake strands (default 30) |
| `--idle` | Fake strands rest instead of working |
| `--agents` | Print live agent state with no window |
| `--mcp` | Serve the chat-calling tools over stdio; Nova starts this itself for its chats |

`--agents` takes these options:

| Option | Effect |
|---|---|
| `--prompt <text>` | Launch an agent with this prompt |
| `--cwd <dir>` | Folder to run in |
| `--model <m>` | Model |
| `--effort <e>` | Effort level |
| `--mode <m>` | Permission mode |
| `--fast`, `--persistent`, `--eco`, `--feather` | Start it in that mode |
| `--once` | Print its messages as JSON and quit when it is finished |
| `-- <args>` | Pass the rest to `claude` |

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
  rate while you interact or zoom in close, 60 fps while agents work, 15 fps
  when nothing moves and nothing at all while minimised or hidden. Strands
  nothing touches are simulated about ten times a second at the default zoom,
  more often as the camera comes closer and every frame at the closest zoom,
  so they drift without visible jumps.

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

## Project layout

```
src/
  agents/    agent model, CLI driver, transcript watcher, usage
  scene/     camera, strand simulation, stars, nucleus, picking
  ui/        glass panels, text, lists, popups, bars, hover card
  platform/  window chrome, tray, toasts, taskbar flash, paths
  main.rs    event loop, app state, frame pacing
docs/        features, hotkeys, privacy, design, architecture
assets/fonts Inter and Literata (SIL OFL), Nova Icons (a subset of Fluent UI System Icons, MIT); licences beside them
```
