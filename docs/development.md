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
| `--first-run` | Show the layout choice a new install starts with |
| `--strands N` | Show N fake strands (default 30) |
| `--idle` | Fake strands rest instead of working |
| `--agents` | Print live agent state with no window |
| `--mcp` | Serve the chat-calling tools over stdio; Nova starts this itself for its chats |
| `--maker` | Run an image or video chat as an ACP agent over stdio; Nova starts this itself |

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
  once a second, using the same event model as launched agents. A finished
  session keeps only its last question and answer in memory until you open it.
- **Rendering**: wgpu with HDR bloom and an adaptive frame rate: the display
  rate while you interact or zoom in close, 60 fps while agents work, 15 fps
  when nothing moves and nothing at all while minimised or hidden. From
  3,000 strands the scene animates at 30 fps while nobody touches it. Strands
  nothing touches are simulated about ten times a second at the default zoom,
  more often as the camera comes closer and every frame at the closest zoom,
  so they drift without visible jumps.

## Performance

Nova is built to stay out of the way while agents run. The
targets are under 1% CPU, 10% GPU and 100 MB with up to 50 strands, and under
2% CPU, 25% GPU and 200 MB with more than 1,000. These numbers were measured
on a laptop with a Radeon 890M integrated GPU and 24 threads, in a 2560x1600
window with agents working. The first two rows are from v0.5.1, the rest from
v0.4.16:

| State | Frame rate | GPU | CPU | Memory |
|---|---|---|---|---|
| 8 to 40 strands | 60 fps | 8 to 9% | 0.4 to 0.6% | 10 MB |
| 1,000 test strands | 60 fps | 18 to 19% | 1.4% | 15 MB |
| 1,150 strands of real sessions | 60 fps | 10 to 15% | 1.6% | 163 MB |
| 3,230 strands of real sessions | 30 fps | 8 to 10% | 1.7 to 2.0% | 183 to 191 MB |
| You move the mouse, 40 strands | Display rate (120 fps here) | 17 to 18% | 1.0% | |
| You move the mouse, 1,000 test strands | Display rate (120 fps here) | 44% | 3.2% | |
| Minimised or in the tray | Nothing drawn | | | |

CPU is the share of all cores, and memory is the private working set, the
number Task Manager shows. Memory Nova has reserved is higher and did not
change: about 145 MB in this window, nearly all of it the graphics driver and
the render targets, which the processor never reads after start-up.

- **Frame pacing**: Nova draws only as often as the scene needs. Before this,
  the same scene ran at about 460 fps and used 83% of the GPU.
- **Memory**: the renderer asks the GPU allocator for small memory blocks that
  do not grow, a small descriptor heap and two swap-chain buffers. On Windows
  Nova hands the pages it no longer reads back to the system 8 seconds after
  it starts or is resized, 30 seconds after it loses focus, and when it hides
  to the tray. Pages it still uses come straight back.
- **Clears**: a pass that draws over every pixel of its target does not clear
  the target first. The picture is the same, pixel for pixel.
- **Text**: a message that changes width wraps its shaped text again instead
  of shaping it from scratch. Rows out of view keep their old height until a
  frame has 2 ms to spare for them, and text no longer shown is freed over
  several frames.
- **Measure it yourself**: `nova --stats --strands 8` prints frames per second
  and CPU time per frame (mean, 95th percentile and worst) each second. With
  `--script`, the step `stats:<name>` prints one named line for the frames
  since the last one, so each move of a script is timed on its own.

## Project layout

```
src/
  agents/    agent model, CLI driver, transcript watcher, usage
  scene/     camera, strand simulation, stars, nucleus, picking
  ui/        glass panels, text, lists, popups, bars, hover card
  platform/  window chrome, tray, toasts, taskbar flash, paths
  main.rs    event loop, app state
  app/       what the window does, one file per topic
  privacy.rs what privacy mode hides, and the stand-in names
docs/        features, hotkeys, privacy, design, architecture
assets/fonts Inter and Literata (SIL OFL), Nova Icons (a subset of Fluent UI System Icons, MIT); licences beside them
```

Privacy mode masks a name by what it is. A view, notice, tooltip or notification
that shows one passes it through `privacy::chat`, `project`, `folder`, `account`,
`server`, `branch`, `title`, `repo`, `file`, `dir`, `place`, `label` or `milestone`,
which give the real text while the mask is off. `Ui` also searches all drawn text for known names,
paths, emails and keys, but only as a net for names inside sentences: it skips
names that are too short or that match Nova's own words, which `build.rs` collects
from the string literals in `src`. A view that lists names which are not in the
config or the store adds them in `Shell::names`. Use `prose` only for the text of
a message, which stays readable. The test
`a_masked_window_looks_the_same_whatever_the_names_are` draws the views with odd
names and fails on any difference, so add a new view to `private_views`.
