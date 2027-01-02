# Nova: architecture

One Rust binary, one crate to start, four modules. Split into crates only if build times demand it.

```
src/
  agents/    agent model, CLI driver, transcript watcher, usage   (no GPU, unit-tested)
  scene/     camera, strand simulation, stars, nucleus, picking
  ui/        glass panels, text, text input, lists, popups, bar, prompt bar, hover card
  platform/  tray, single instance, taskbar flash, child cleanup, OS settings; windows.rs and unix.rs behind one surface
  channel.rs local status channel for other apps, such as Luma's taskbar
  config.rs  defaults and recent folders in config.toml, scratch directories
  main.rs    winit event loop and app state
  app/       what the window does, one file per topic: launch, send, poll, act, frame, pointer, notify
  util.rs    small helpers every module uses
```

## Dependencies

| Need | Crate |
|---|---|
| Window and input | `winit` |
| GPU | `wgpu` |
| Maths | `glam` |
| Text shaping, rendering and editing | `glyphon` (`cosmic-text`) |
| Child processes | `std::process`, one reader thread per agent |
| JSON | `serde_json` |
| External sessions | one-second poll of the session registry and transcript tails, no watcher crate |
| Folder dialog | `rfd` |
| Clipboard | `arboard` (text only) |
| Settings file | `toml` |
| Tray, toasts, taskbar flash, job object (Windows) | `windows-sys` (Shell_NotifyIcon, FlashWindowEx, job objects), `windows` (WinRT toasts, SAPI dictation) |
| Terminal tab, process group, time zone (macOS, Linux) | `libc` (openpty, setpgid, localtime_r) |
| Accessibility | `accesskit`, `accesskit_winit` |
| Icons | Segoe Fluent Icons (Windows 11 system font), or Segoe MDL2 Assets where it is missing (Windows 10), through the text renderer; Phosphor once other platforms are built |

## Agents

**State model.** `Agent { id, parent, source: Spawned | External, folder (where it works now), home (the folder it is listed under), model, effort, mode, status, title, context_pct, tokens, started, ended, files: {path, added, removed}, steps: ring buffer, pending_permission }`. Every input, live stream or transcript file, becomes the same `AgentEvent`, so the scene and UI never care where an agent came from.

**Spawned agents.** Each is a `claude` child process in the chosen folder:

```
claude -p --input-format stream-json --output-format stream-json --verbose
       --include-partial-messages --session-id <uuid>
       --model <m> --effort <low|medium|high|xhigh|max>
       --permission-mode <auto|manual|acceptEdits|plan> --permission-prompts host --permission-prompt-tool stdio
```

These flags exist in the installed CLI (2.1.337). Stdin stays open so further messages go to the same session. Stdout is read line by line into `AgentEvent`s. Permission requests arrive on stdout and are answered on stdin; message shapes are in [spikes/1-stream-json.md](spikes/1-stream-json.md). On Windows all children sit in one job object so none outlives Nova; on macOS and Linux Nova leads its own process group and signals it on exit.

**Subagents.** Stream messages from a subagent carry the parent's tool-use id; the parent's Agent tool call gives the description, type and model. On disk they are `~/.claude/projects/<slug>/<session>/subagents/agent-<id>.jsonl` with a `.meta.json` holding `agentType`, `description`, `toolUseId` and `spawnDepth` (seen on this machine).

**External sessions.** Once a second Nova reads the live-session registry `~/.claude/sessions/<pid>.json` (never the `.key` files), drops entries whose pid is gone, and tails each live session's `<session>.jsonl` and its `subagents/` files from the last read offset. New lines are parsed with the same event mapping. The registry's `busy` or `idle` sets the status and its `name` the title. Headless sessions that are not in the registry are picked up in M5. Session ids Nova spawned are skipped so nothing shows twice. Resuming an idle external session runs `claude -p --resume <id> --fork-session ...`, which leaves the original transcript untouched. An ended session is lean: `Watcher::rest` drops all but its last question, answer and step, its pictures are never read (`lines::read` also skips what Nova shows nowhere, such as API request logs and hook output), and `Watcher::whole` reads it back when a chat opens it or before a resume, hand-off or rewind. The eight opened last stay whole. The folder scan relists a folder only when it changed, holds a file written in the last ten minutes, or on every tenth pass. A session id found in several project folders (a linked or renamed one) counts once, as the file written last, and a session already followed in one file is never read from another. `stall::step` names the steps of the window thread; one that takes 0.4 s or longer is written to the log.

**Pages from MCP servers.** `apps.rs` hosts MCP Apps (spec 2026-01-26) in spawned Claude chats on Windows. `mcp_status` tells which tools have a `ui://` page, `mcp_read_resource` fetches it, and a page's `tools/call` becomes `mcp_call` with `check_permissions: true`, all through `Driver::ask`. The page sits in a sandboxed iframe with its own made-up origin, inside a shell page from another origin that only passes messages; both are served from memory with a real `Content-Security-Policy` header, which `policy` builds from `_meta.ui.csp`. `heard` checks every message before anything acts on it. The view is a child window that clips it to the visible part of the messages. At most two pages off screen stay loaded.

**Per-strand numbers.**
- Context %: input plus cache tokens of the latest assistant message, over the model's window. The window comes from the turn result (`modelUsage.<model>.contextWindow`); transcripts never state it, so external sessions assume 200k until the context outgrows that.
- Files and lines: from Edit and Write tool calls and their results.
- Steps: the last tool calls, each as tool name plus its main argument.
- Tokens: summed per assistant message, so live streams and transcripts count the same way; a stream reports output tokens early, so spawned agents read slightly low. Duration: from the turn result message.
- Debug: `nova --agents [--prompt <text> --cwd <dir> --model <m> --effort <e> --mode <m>]` prints live agent state with no window.

**Usage (5h and 7d).** Source chosen in M0, tried in this order: rate-limit events in the stream output; a status line hook that writes its input JSON to a file Nova reads; the OAuth usage endpoint using the local Claude credentials. Whichever is used, the token is never logged or sent anywhere but Anthropic.

**Slash commands.** The session init message lists available commands and skills. Nova caches that list per folder for autocomplete.

**Image and video chats.** A model id that starts with `make:` is a chat with Nova itself: `agents/acp.rs` starts `nova --maker`, which speaks ACP on stdio, so stop, resume and history work as in any other provider's chat. `make.rs` then either runs the provider's CLI once in an empty folder and allows only its image and video tools, or calls a ComfyUI or `/v1/images` server through `curl`. The `make_image` and `make_video` tools call the same `make::run` on a thread.

**Threads, results and the check loop.** `team.rs` holds what a coordinator and its threads share: the results of `thread_result`, the check loops and the task list, saved together in `team.json`. It has no clock and starts nothing: each function takes an event (a form, a turn that ended, a stop) and changes the state. A thread without a form whose background task still runs is held (`fn step`, which is given the time); `about_to_wait` wakes for the earliest deadline in `fn wakes`. `app/team.rs` turns the end of a turn into those events (`fn thread_ended`), reads git on a thread of its own (`fn look_at`), and sends the next prompt when the other chat is free (`fn advance_team`). A loop goes checking, faults, fixing, fixed and back to checking; the round is counted in the saved state, and a loop read from disk is always halted, so only a message from the coordinator starts it again. Every prompt Nova writes for a loop says that what it quotes is another chat's output.

**Lessons.** `lessons.rs` holds one `Hub`, saved in `lessons.json`. While the switch is on, `app/send.rs` passes it what each chat prints (`hear`), what the user types (`asked`) and what the user does (`signal`), all without a model. When a turn ends, `take` gives the chat's moments to a thread that runs one `claude -p --model haiku --safe-mode` with a JSON schema (`ask`); `took` merges the answer into known lessons or adds new ones. `note` picks the lessons for a prompt and puts them in a `<nova-lessons>` block, so every CLI gets them the same way; `told` records that they arrived, and `roles::typed` and `context::typed` take the block out of what Nova shows. The hub has no clock.

## Scene

- **Strand simulation (CPU).** Each strand is about 48 points. Rest shape: a curve from the nucleus along its cluster direction with slow noise drift. Each frame a critically damped spring pulls points to the rest shape. Points near the cursor ray are pushed sideways with a smooth falloff. Dozens of strands cost almost nothing.
- **Strand drawing.** Points go to a vertex buffer; the vertex shader expands them into camera-facing ribbons, several filaments per strand with small offsets. Additive blend into an HDR target. Pulse position and fade are per-strand uniforms.
- **Stars.** Instanced points; the vertex shader applies the lens offset from the cursor position.
- **Post.** Bloom from a half-resolution mip chain. The same blurred chain feeds the glass panels, so glass costs no extra blur pass. The bottom bar is a lens instead: it samples the sharp HDR scene 16 times a pixel. Passes that cover every pixel of their target do not clear it first.
- **Camera.** Orbit with yaw, pitch and distance targets; shown values ease toward targets using frame time. Selecting a strand eases the camera toward it.
- **Vault.** `atlas.rs` turns the notes `vault.rs` reads into stars on a thread of its own: links and tags per note, a group per folder, and a slot per note inside its group. Groups and slots are saved in `vault-places.json`, so a star keeps its place. `scene/galaxy.rs` holds the instances and eases their glow; the renderer uploads them only when its `stamp` changes, and draws no frame while stamp, camera and interface are the same. `ui/sky_view.rs` is the search, filters, names and picking over them, and `app/pointer.rs` `fn fly` keeps one camera stand for the agents and one for the notes.
- **Picking.** Cursor distance to each strand's undisturbed curve in screen space; nearest within a threshold wins. Using the undisturbed curve means the push effect never moves a strand out from under the cursor.
- **Labels.** Tip positions are projected to screen and drawn as UI text, sorted by depth.

## UI

A small immediate-mode kit, only the widgets Nova needs: panel (glass), label, icon button, text input, eased scrolling list, popup menu, tabs. Text input wraps `cosmic-text`'s editor and handles selection, clipboard and IME events from `winit`. Every widget also emits an AccessKit node, and all actions are reachable by keyboard.

As built in M3 (`src/ui/`):

- `mod.rs`: `Ui` holds the frame's input, the draw lists (rounded quads and text items), a cache of shaped labels and the text inputs. Widgets: `panel`, `button`, `text`, `menu` (popup list with eased open and eased scrolling, arrow keys, Enter, wheel).
- `input.rs`: `TextInput` over the `cosmic-text` editor: selection by keyboard and mouse, word motion, clipboard, wrapping. IME text arrives as commits only; the preedit string is not drawn yet.
- `render.rs` and `ui.wgsl`: one instanced pipeline for quads (rounded-box SDF, border highlight, glass fill sampled from bloom mip 3, or the lens fill from the HDR scene) and `glyphon` for text, both drawn in the composite pass. All quads draw before all text, so overlapping panels are not layered.
- `bar.rs`: `Shell` and its per-frame `build`. Its parts are child modules in files beside it (`bottom_bar.rs`, `panel.rs`, `settings.rs`, one per card), which see its private fields. It builds the bottom bar, its pickers and the prompt bar from `Config`, and returns `Launch(prompt)` or `ChooseFolder` to `app/act.rs`. Slash commands come from each agent's init message, cached per folder, with the latest list as the fallback.

As built in M4:

- `scene/mod.rs`: `Scene::pick` measures the cursor against each strand's undisturbed curve in screen space. A subagent strand stores its parent's id and the parent's length when it was spawned, and its root follows that point on the parent every frame. `scene/live.rs` sets the tip glow colour from the status (amber for a permission request, red for an error); the blink is computed in `render.rs`.
- `agents/`: each agent keeps its last 64 messages (`AgentEvent::Text`). The stream does not echo prompts, so `app/send.rs` records what the user sends; transcripts carry them already.
- `ui/inspect.rs`: tip labels (nearest first, hidden when they overlap a nearer label or a panel), the hover card, the Allow and Deny row, and the Messages, Tool calls and Files lists.
- `ui/bar.rs`: a strand click opens the prompt bar aimed at that agent. Enter sends to it and keeps the bar open; Alt+Z or the chevron expands the history. Subagents and ended sessions show the reason instead of an input. `Shell::build` takes a `View` (store, hover, live drivers, tips) and returns `Launch`, `Send`, `Answer` or `ChooseFolder`.
- `ui/mod.rs`: labels can wrap to a width, and `Ui::scroll` gives an eased list that keeps the newest rows in view.
- `app/pointer.rs`: the hover card stays for 0.12 s after the cursor leaves the strand so the cursor can reach its buttons. Script steps `strand:N` (point at strand N) and `await:<status>` (hold until an agent has that status) make a real session checkable without frame counting.

As built in M5:

- `agents/lean.rs`: an ended chat is kept in memory without its history (`Agent::shed`). `chats-<hash>.txt` in Nova's settings folder, one file per Claude config folder, holds these lean chats, so a start does not read every transcript again. A line counts only while the size and time of the transcript and of its subagent and workflow files are the same and the Nova version is too; opening a chat always reads the transcript.
- `agents/watch.rs`: besides the registry, the watcher lists transcripts written in the last 10 minutes (`projects/*/<session>.jsonl`) and shows the ones that are neither registered nor spawned by Nova. Such a session counts as working while its tail says so and the file was written in the last 5 minutes; otherwise it is done, ended at the file's modification time. This is also the rebuild on launch. Walking hundreds of project folders takes about 0.1 s, so that walk runs on its own thread (`Watcher::background`) and the one-second poll on the UI thread only reads the registry and the tails (about 2 ms). When a followed chat is also listed under another folder, that thread also compares the two files: a file that is gone, or the same one under a second name, is followed under the listed name, and a real copy stays where it is.
- `agents/mod.rs`: `Agent::fade` goes from 1 to 0 over `FADE` (10 minutes) after an agent ends; `Store::expire` removes agents at 0 together with their subagents, `Store::touch` restarts the fade (a strand click), `Store::fork` copies an agent's history under a new id.
- Resume: sending to a root agent with no live driver starts `claude --resume <id> --fork-session` in the agent's folder with its model, effort and mode. The fork is a new spawned agent with the old history; the prompt bar moves to it. An external session that is still busy shows the reason instead of an input.
- `scene/live.rs`: `Scene::sync` sets each strand's brightness from the fade (never below 0.1) and drops strands whose agent is gone. `app/frame.rs` draws a faint folder name just past the longest strand of each folder's cluster; agents without a folder are labelled `no folder`.
- Script step `strand:<text>` also accepts part of an agent's title.

As built in M6:

- Window: undecorated `winit` window with the native shadow and DWM rounded corners. `Shell::chrome` draws minimise, maximise and close at the top right; a press in the top 32 px drags the window (`drag_window`, so Aero snap works) and a double press maximises; within 6 px of an edge the cursor changes and a press resizes (`drag_resize_window`). Close hides to the tray; Ctrl+Q or the tray menu quits, asking first when agents are busy.
- `platform/windows.rs`: the tray icon is a hidden window on the winit thread (winit's message loop dispatches it) with `Shell_NotifyIconW`; left click shows Nova, right click opens Show Nova / Quit, and it is re-added on `TaskbarCreated`. Toasts are tray balloons (Windows 11 shows them as toasts); clicking one opens the aimed prompt bar on that agent. No AUMID or COM activator, so a toast click does nothing once Nova has quit. `FlashWindowEx` flashes the taskbar button. At start Nova puts itself in a job object with `KILL_ON_JOB_CLOSE`, so every `claude` child and its own children end with Nova, even on a crash or a forced kill.
- `platform/unix.rs` (macOS and Linux) has the same functions, so callers have no OS branches. There is no tray, splash or global hotkey: `Tray::new` only keeps the event sink and returns `None`, so closing the window quits and `--hidden` still shows it. A second launch connects to `nova.sock` in the settings folder (`~/Library/Application Support/nova` on macOS, `$XDG_CONFIG_HOME/nova` or `~/.config/nova` on Linux), hands over its request and exits. Nova calls `setpgid(0, 0)` at start and sends SIGTERM to its group at exit, so its children end with it; a crash or SIGKILL leaves them running. Notifications go through `osascript` or `notify-send` with no buttons, API keys through `security` (Keychain) or `secret-tool` (libsecret), deletes through Finder or `gio trash`, and links through `open` or `xdg-open`. The terminal tab is a PTY from `openpty` running `$SHELL`. Dictation is Windows only. The updater opens the release page instead of running an installer.
- Alerts: `app/notify.rs` remembers each agent's last status; a new permission request, or a root agent going from working to waiting, done or error, raises a toast and a flash when Nova is not focused. Every `Toast` has a `Kind`, and `Config::tells` decides if that kind shows: `notifications` in `config.toml` turns all off, and `alert_permission`, `alert_question`, `alert_plan`, `alert_finished`, `alert_failed`, `usage_alerts`, `alert_limit`, `alert_updates` and `alert_running` one each; `alert_subagents` and `alert_scripted` quiet subagents and agents the user did not start (`Agent::scripted`, read from a transcript's `entrypoint` and `derived-from` line, or a chat in `called`).
- Settings file: `config.toml` also holds `window = [x, y, w, h]` (physical pixels of the last normal size) and `maximized`, saved when the window hides or Nova quits. A saved position on a monitor that is gone is ignored.
- Accessibility: widgets call `Ui::describe(key, role, label, rect)`; `app/access.rs` turns the list into one AccessKit tree per frame (only while a screen reader is active, through `accesskit_winit`). Nodes: window controls, bar pickers and usage, menu items, the prompt input with its text, Allow and Deny, and one button per strand. A Click action replays a pointer click at the node's centre through the script queue.
- Keyboard: Alt+N and Alt+Shift+N cycle strands (the hover card follows the selection), Tab and Shift+Tab move the focus ring, Enter opens the selected strand or a new prompt, Escape clears the selection, F6 moves focus into the bottom bar (Left and Right walk the pickers, Enter or Space opens one, Escape or F6 leaves). Script steps `click:<label>` (press the access node whose label contains the text) and keys `F6`, `ArrowLeft`, `ArrowRight` exercise this.
- Release build: `windows_subsystem = "windows"`, with the parent's console attached when Nova gets arguments; `claude` is started with `CREATE_NO_WINDOW`. `build.rs` embeds `assets/nova.ico` with `winresource`. `installer/nova.iss` (Inno Setup, per-user) and `.github/workflows/ci.yml` (pushes and pull requests: tests on Windows, Linux and macOS; the release build, installer and simulator check run beside them when `Cargo.toml` names a version that has no tag yet, or when a pull request touches the files they depend on; on `main` it publishes a release when `Cargo.toml` names a version that has no tag yet, with that version's `CHANGELOG.md` section as the notes; before that the `sign` job signs `nova.exe` and the installer built around it with Azure Artifact Signing, and waits for approval in the `release` environment). `src/update.rs` reads the latest release with the system `curl.exe`, downloads the installer and runs it silently outside Nova's job object; the installer starts Nova again.

## Coordinator tools

- `joint.rs` holds the tools `join_threads`, `clean_up` and `allow_merge` (coordinators only) and `heavy` and `edit_files` (every chat with Nova's tools). `calls.rs` lists them, and `fn call` hands them to `joint_call`. Git work and the queue run on threads; results come back through `joint::Shared` and a wake of the event loop. A call that takes longer than 10 minutes answers "still runs" and the result follows as a message.
- `joint/tree.rs` makes worktrees for providers other than Claude (`plan` picks the path, `grow` runs on the driver's thread before the CLI starts), joins threads, and checks and removes finished worktrees. Work counts as merged when its tip is an ancestor of main, when `git cherry` finds every commit or the whole branch as one patch, or when merging it would leave main's tree as it is. Removal checks again, renames the folder first (which fails while a program uses it), forgets the worktree, deletes the branch only at the checked commit, then deletes the folder without following links.
- `joint/overlap.rs` compares two worktrees with `git diff -U0` from their merge base and matches the function names in the hunk headers, with git's own language patterns. A header that names a whole block, such as `impl`, counts only when the lines are close.
- `joint/queue.rs` keeps the queue in `%APPDATA%/nova/joint/heavy.json` behind a file lock. Each window holds a lock on its own `.live` file, so a crashed window's places are dropped by the next one that looks. Only a window with a waiting chat looks again, every 2 seconds.
- `%APPDATA%/nova/joint/told.json` remembers which warnings and passed commits were told, and the worktree of each resolved thread.
- `pr.rs`: `gate` holds auto-merge back while `Gate::waits` names open threads for the branch and no OK for that commit was given.

## Status channel

`channel.rs` lets another program on this computer show and answer chats. It runs only while `status_channel` in `config.toml` is on.

- **Threads.** One thread accepts on a random port of 127.0.0.1, and each client has one that reads and one that writes. The UI thread only puts lines in a client's bounded queue (256) and is woken with `UserEvent::Lines` when an action arrives, so nothing polls. `State::share` starts and stops the channel, applies actions and publishes; `Channel::publish` compares a hash per chat and sends only what changed.
- **Finding it.** `status-channel.json` in Nova's settings folder holds `{"v":1,"port":12345,"token":"...","pid":123}`. It is written to a private file first, then renamed. The token is new at every start and every time the switch goes on. The file goes when the switch goes off or Nova quits; after a crash it can stay, so check `pid`. A second window leaves a file that is already there alone.
- **Lines.** Newline-delimited UTF-8 JSON, one object per line, at most 64 KB. The first line must come within 5 seconds: `{"v":1,"type":"hello","token":"...","client":"luma"}`. Anything else, such as an HTTP request, a wrong token or a fifth client, is closed without a reply. A client that stops reading is dropped.
- **Nova sends** `{"type":"snapshot","v":1,"chats":[],"limits":[]}`, then `{"type":"chat","chat":{}}`, `{"type":"gone","id":"..."}` and `{"type":"limits","limits":[]}`. Chats that do not fit in the snapshot's 64 KB follow as `chat` lines.
  - Chat: `id`, `title`, `project` (folder name only), `provider`, `session`, `model`, `status` (`working`, `waiting`, `needs_permission`, `done`, `error`), `changed_at` (seconds since the Unix epoch) and `pending`, which is null or `{"request","kind","tool","summary","questions"}`. `session` is the provider's own session id (for Claude Code the one `claude --resume` takes), null until there is one, and a change of it is pushed like any other. `kind` is `permission` or `question`; each question has `question`, `header`, `multi` and `options` with `label` and `description`. A form too large to send has no questions and can only be opened.
  - Limit: `provider`, `login` and `windows` with `label`, `used` (0 to 1) and `resets_at`.
- **The client sends** an `id` of its choice with each action: `{"type":"permission","id":1,"chat":"...","request":"...","allow":true}`, `{"type":"answer","id":2,"chat":"...","request":"...","answers":[{"choices":["label"],"text":null}]}` with one entry per question, or `{"type":"open","id":3,"chat":"..."}`. `{"type":"run","id":4,"signal":"deploy-failed","text":"what happened"}` has no `chat`: it starts the schedules made with `/schedule on signal:deploy-failed`, and `text` (optional, at most 4,000 characters) goes to them as quoted text. The reply is `{"type":"result","id":1,"ok":true}`, or `ok` false with `error`: `stale`, `unknown_chat`, `unknown_signal`, `bad_request` or `failed`.
- **`request`** names one request and never comes back. An action for a request that was handled or replaced is `stale`.
- **What is listed.** The newest 100 main chats Nova runs. A subagent's request shows on its main chat. Terminal sessions are left out: Nova cannot answer them, and it stops looking at them in the tray.
- Titles, folders, logins, summaries and questions go through `privacy.rs`, as notifications do.

## Work off the UI thread

- **Long transcripts.** `State::ready` asks the watcher's loader thread for a chat whose transcript is over 512 KB and says whether it is there yet. Whatever needs the whole chat asks first: a message waits in the chat's queue (`Shell.reading` holds it back), a rewind in `State.later`, a tool call in `calling`, and crashed chats in `resuming`, which starts as many as fit in 8 ms per frame.
- **Saves.** `config::save_whole` hands the text to a writer thread that keeps the last text for each file. `config::finish_saves` waits for it before Nova exits. Read a file back only at start, or after `finish_saves`.
- **Ending an agent.** Dropping a `Driver` kills the process at once and waits for its end on a thread.
- **Opening the browser** runs on a thread, since Windows waits for the browser to start.

## Frame pacing

- Interaction or working agents: display refresh rate.
- Nothing moving but ambient drift: about 15 fps.
- Crowds: from 3,000 strands (`CROWD`) animation runs at 30 fps while untouched.
- Minimised, hidden to tray or fully occluded: no frames; agent events still update state and can raise toasts.

## Storage

`%APPDATA%/nova/config.toml`: defaults for model, effort and mode, recent folders, alert toggles, window geometry. Scratch directories for folderless agents live under `%LOCALAPPDATA%/nova/scratch/`. On launch Nova rebuilds strands from Claude's transcripts, through the cache of `agents/lean.rs`, for sessions still running or ended in the last 10 minutes.

## Tests

- `agents/`: recorded stream and transcript fixtures replayed into the state model, asserting status, context %, file counts and subagent parenting.
- `scene/`: picking and spring maths as plain unit tests.
- `ui/`: prompt flow (typing, completion, Enter, Escape, outside click), usage text and easing as plain unit tests; they need fonts but no GPU.
- Rendering and UI are checked by running the app. `nova --script "move:0.5,0.5;down;up;text:hello;key:Enter;wait:120"` feeds pointer and key steps one per frame (positions are fractions of the window) and ignores real input, so a run can be captured without touching the mouse. Synthetic Win32 messages do not work for this: posted key messages carry no text, and posted mouse moves are followed by a leave event.
