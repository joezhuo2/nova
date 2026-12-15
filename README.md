<p align="center">
  <img src="assets/banner.webp" alt="Nova">
</p>

<p align="center">
  <a href="https://github.com/joezhuo2/nova/releases/latest"><img src="https://img.shields.io/github/v/release/joezhuo2/nova?logo=github&color=orange" alt="release"></a>
  <a href="https://github.com/joezhuo2/nova/releases"><img src="https://img.shields.io/github/downloads/joezhuo2/nova/total?logo=github&color=blue" alt="downloads"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey" alt="platform: Windows, macOS, Linux">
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

> Nova is a native app for working with Claude Code, built to replace
> the desktop app and the terminal with something easier to navigate and more
> quality-of-life features. Every agent is a strand of light leaving an orange
> nucleus: launch agents, watch them work, answer permission requests and
> resume sessions, all from one window.

<p align="center">
  <img src="assets/demo.webp" alt="Nova demo at 60 frames a second: orbiting the strands, allowing a permission request, a chat's tool calls, files and diff, then the command palette opening Usage history" width="720">
</p>

<p align="center">
  <img src="assets/constellation.webp" alt="Strands for twelve agents in four project folders" width="32%">
  <img src="assets/card.webp" alt="A strand's card with a permission request and Allow and Deny buttons" width="32%">
  <img src="assets/chat.webp" alt="A chat showing a Markdown message with a code block and a table" width="32%">
</p>

<p align="center"><sub>The demo and screenshots show placeholder agents from <code>nova --demo</code>.</sub></p>

> [!IMPORTANT]
> Nova drives the Claude Code CLI. If it is missing or signed out, the
> **Setup** card opens on start and installs it and signs you in, with no
> terminal.

## Install

Get the latest installer from
[Releases](https://github.com/joezhuo2/nova/releases/latest).

- Run the installer, then open Nova from the Start menu.
- Nova adds a tray icon.

> [!IMPORTANT]
> Closing the window does not quit Nova. It hides to the tray and agents keep
> running. Click the tray icon to bring it back, or right-click it and pick
> Quit. Nova tells you this once, the first time you close it.

### macOS and Linux

Releases also carry `nova-VERSION-macos-arm64.tar.gz` and
`nova-VERSION-linux-x64.tar.gz`: unpack one and run `./nova`. They are plain
binaries with no `.app` bundle, package or signature; on macOS, clear the
download quarantine first with `xattr -d com.apple.quarantine nova`.

What is different there:

- No tray, splash or global show hotkey. Closing the window quits Nova (it
  asks first while agents are working), and Settings has no **Launch at
  login**.
- Settings live in `~/Library/Application Support/nova` on macOS and in
  `$XDG_CONFIG_HOME/nova` (else `~/.config/nova`) on Linux. A second launch
  hands over to the Nova already running.
- Notifications come from `osascript` (macOS) or `notify-send` (Linux) and have
  no Allow or Deny buttons.
- API keys are kept in the Keychain through `security` (macOS), or in the
  system keyring through `secret-tool` after `zenity` asks for them (Linux).
- Deleting a session, skill or memory file moves it to the Trash through Finder
  (macOS) or `gio trash` (Linux); without them the delete fails and the file
  stays.
- The terminal tab runs your `$SHELL` in a pseudo-terminal. Dictation, voice
  chat and the Preview tab are Windows only.
- Updates are found as on Windows; installing one opens its release page.
- Shortcuts use Ctrl on macOS too.
- Children of Nova end when it quits, not when it crashes or is killed.
- On Linux, Nova needs these libraries and tools:
  `sudo apt install libxkbcommon-x11-0 libwayland-client0 libxcursor1 libxi6 mesa-vulkan-drivers xdg-utils libnotify-bin libsecret-tools zenity libglib2.0-bin`.

## What you see

- **Strands**: each agent is one strand leaving the nucleus. Colour shows the
  model (Fable gold, Opus orange, Sonnet pale blue, Haiku ice white, grey if
  unknown), and length shows how much of the context window is used. Settings >
  General has a colour row for each model in the model list.
- **Activity**: a bright pulse runs along the strand on each tool call.
- **Tip label**: a short title and a status: `working`, `waiting`,
  `needs permission`, `done` or `error`. The tip glows amber when the agent
  needs you, and red on an error.
- **Grouping**: a subagent is a thinner strand branching off its parent. A
  Kiro CLI run that a Claude Code chat starts from its shell
  (`kiro-cli chat --no-interactive`) is a subagent of that chat too, with its
  steps, edits and context, and Kiro's usage ring refreshes when it ends.
  Strands from the same project folder cluster together under a faint label.
- **Lifetime**: a finished strand dims and fades away after about 10 minutes.
  Settings > General sets the time, or never, and can limit how many strands
  the scene shows. The time counts from the session's last message, so an old
  session does not come back when Claude Code rewrites its transcript file.
- **Nucleus**: pulses with total activity, shifts toward red as the 5h limit
  fills, and flares when you launch an agent.
- **Cursor**: stars lens around it, and strands bend away from it.

## What you can do

### Launch agents

- Click the nucleus or start typing to open the prompt bar, then press Enter
  to launch. Press `/` to open it with the slash menu: skills, plugins and
  built-in commands, each with its description. Prompts from MCP servers show
  as `/server:prompt (MCP)` with the server's name once a chat in that folder
  has connected its servers; type arguments after the name and send.
- `Ctrl+Alt+Space` opens a small prompt box over whatever app you are in,
  even with Nova in the tray. Type a prompt and press Enter to start a new
  chat with the bar's folder, model, effort and mode, which the box shows
  under the prompt. `Shift+Enter` adds a line and `Esc` closes it.
- The bottom bar sets folder, model, effort and permission mode (Auto, Manual,
  Accept Edits or Plan). `Alt+F`, `Alt+M`, `Alt+E` and `Alt+P` cycle them.
  While the chat of a running agent is open, the last three change that agent.
  A model your Claude or ChatGPT plan does not include stays in the list,
  dimmed with the plan it is not on, and cannot be picked.
- Pick a folder with the native folder dialog or the recent list. With no
  folder, the agent runs in its own scratch directory.
- In the message box, `@` picks a file, `!` runs a shell command and sends its
  output, and `#` adds a line to the folder's `CLAUDE.md`. `Ctrl+R` searches
  earlier prompts.
- Settings > New agents sets how agents start: a git worktree per session,
  fast mode, the 1M context window on Sonnet, Thinking lines, Claude in Chrome,
  pull request automation defaults and the merge method, next prompt suggestions, extra folders
  they can use, environment variables in `env.txt`, the most turns for one
  message, a spend cap for each agent and text added to the system prompt.
- The bolt button on the bar, left of the gear, turns fast mode and persistent
  mode on for new agents. Persistent mode lets a Codex chat keep working on one
  task for up to 24 hours, on models whose Codex catalog offers it.
- **Import previous sessions**, in the bar's `☰` menu, lists older Claude, Codex
  and Kiro sessions, newest first; pick one to read or continue it in Nova.
- Settings > Accounts keeps Claude logins, API keys (stored in Windows
  Credential Manager) and Bedrock and Vertex profiles. New agents use the
  account you pick. A sign-in button shows on the bar when you are signed out.
- Settings > Providers turns on Codex, opencode, Kiro, GitHub Copilot, Gemini,
  Qwen, Antigravity (Google's `agy` CLI, with its effort levels as separate
  models) and Grok (xAI's `grok` CLI). Each runs through its own CLI and
  sign-in, and its models join the model list, where you can rename and
  reorder them and switch each one on or off. A model its provider stops
  listing leaves the list. Hold `Shift` on a move button to send a model to the top or the bottom.
  A provider whose CLI is missing has a Download button, and Settings >
  Accounts has a sign-in row for each provider CLI that is installed.
- Settings > New agents > Chats can call other chats (off by default) lets the
  agent in a new chat call a chat on any other account, provider or model:
  a Claude chat on your subscription can ask an API-key account, Codex or
  Kiro, and back. Nova gives the agent four tools: `list_targets`,
  `start_chat`, `send_message` and `read_reply`. A called chat is a normal
  chat titled `From <caller>: <prompt>`, with its permission requests in Nova
  as usual. It runs in the caller's folder or one from the bar's folder list,
  never with a freer permission mode than its caller or your default, and
  cannot call further; one chat may start at most 5. Chats already running
  keep what they started with.
- **Workflows**, in the bar's `☰` menu, holds rules that pick the provider,
  model and effort a chat starts on. A rule fires on a Nova action (New chat,
  Review, Security review, Fix CI, Address review comments, Handoff, Scheduled
  prompt), on a prompt prefix such as `/design`, or on keywords in the prompt.
  The first match wins: the action's rule, then prefixes, then keywords.
  **Start from** adds an example rule for coding, review, design or security.
  The prompt bar shows the rule it will use as a chip, and `Alt+W` uses the
  bar's model for that chat. A Handoff rule only picks the model the handoff
  picker starts on. Rules live in `config.toml` as `[[workflows]]`.
- Settings > New agents > **Shared memory for a chat and its subagents** (off
  by default) gives a new chat and the agents it starts one memory for the
  task: its goal, decisions, facts, failed attempts, tests and blockers, kept
  as markdown files in `.nova/context/<task>` in the chat's folder. The agents
  get four tools to search, read, add to and retire entries. Once the chat has
  started a subagent it shows a **Context** tab (`Ctrl+7`), where you read and
  edit the files; lines you change are marked as yours. Nova adds `.nova/` to
  the repository's `.git/info/exclude`, so the files stay out of git.
- When a chat stops on a usage limit or the spend cap, its error row offers
  **Continue on** chips for up to two other providers or accounts that still
  have usage. A click starts a fresh chat there with the conversation so far
  and tells it to carry on. Settings > Providers > **Continue on another
  provider when one runs out** (off by default) does that by itself, in the
  order of the list under the switch. Only Claude tells Nova that a limit was
  reached.
- Settings > New agents > **Continue a chat when its usage limit resets** (off
  by default) tells a chat that stopped on a usage limit to carry on about a
  minute after the limit resets, if it is still open in this run of Nova and
  has not continued somewhere else.

> [!NOTE]
> Effort, `/context`, rewind and Remote control work with Claude only, usage
> rings with Claude, Codex and Kiro, and another provider's chats are not
> listed again after Nova restarts. Grok chats have no plan mode, because its
> CLI offers no modes to other apps.

### Inspect and talk

- Hover a strand for its card: model, effort, folder, status, context, tokens,
  duration, files changed with lines added and removed, and the latest message.
- Permission requests appear on the card with Allow and Deny, with the command
  or path on its own line. Always allow also saves the rule Claude suggests,
  so the same kind of request is not asked again.
- An MCP server that asks for input gets a form card in the chat, or a link to
  open, each with Decline.
- Click a strand to send that agent a message. Expand the chat for its tabs:
  Messages, Tool calls, Files, Diff and Terminal.
- A reply appears as Claude writes it. Rest the cursor on a message to see how
  long ago it was sent, and to copy it. A row in the Tool calls tab shows how
  long ago that call ran.
- The mic button in the message box, or `Alt+V`, dictates: a Whisper speech
  model on this PC turns what you say into text at the caret each time you
  pause. It is given the file names and identifiers from the chat's last
  messages, so it spells them the way the chat does. The first use downloads
  the model (148 MB, English) to `%APPDATA%\nova` and shows the progress. The
  button, `Alt+V` or `Esc` stops it.
- `Alt+Shift+V` starts voice chat with the open chat: Nova sends what you say
  when you pause, reads the reply aloud without its code blocks, then listens
  again. What the microphone hears while the agent works or Nova speaks is
  thrown away.
  `Esc`, `Alt+Shift+V` or `Alt+V` ends it.
- `/cloud PROMPT`, the More menu's **Cloud session** row or `Alt+K` sends a
  prompt to a new cloud session on claude.ai/code. It shows in the session
  list with a cloud icon and its link. **Teleport** in its ⋯ menu, or `Alt+T`,
  brings it into a local chat. Nova lists only the cloud sessions it started,
  until it restarts.
- `Enter` on a working agent steers it at once, `Ctrl+Enter` queues the
  message until it is idle, and `Esc` stops the turn.
- Plans and questions appear as cards in the chat: approve a plan or keep
  planning with feedback, and answer questions with options or your own text.
- To-do lists and tasks show as a live checklist. Thinking folds to one line;
  click it to read it.
- **Rewind**: hover a message you sent to fork the chat from before it, with
  or without restoring the files changed since. **Undo this turn's file
  changes** in the same menu puts back only the files that turn changed and
  leaves the chat as it is: it lists the files, a second click confirms, a
  file the turn created goes to the Recycle Bin, and **Redo this turn's file
  changes** brings them back while Nova stays open.
- **Handoff**: the row in a chat's ⋯ menu, or `Alt+G`, opens a list of every
  signed-in provider and model with the chat's own model picked, so `Enter`
  keeps it. Nova then asks the chat for a summary and starts a fresh chat from
  it on that model, in the same folder with the same effort and mode. Use it
  when a chat is near its context limit or to move the work to another
  provider. The chat has to be running in Nova, so send a reopened chat a
  message first; `Esc` or Stop cancels it.
- **Edit and resend**: the pencil beside a message you sent puts its text in
  the message box with an "Editing an earlier message" row. `Enter` asks the
  Rewind question (Resend, or Resend and restore files) and sends the edit from
  before that message in a new chat; `Esc` or Cancel brings your draft back.
- **Compaction**: a divider line marks where the conversation was compacted
  (auto or manual, and how many tokens it held before), live and in loaded
  transcripts; "Compacting the conversation…" shows while it runs.
- **Extra folders**: `/add-dir PATH` in a chat lets it use another folder at
  once, without a restart (`~` is your home folder, relative paths count from
  the chat's folder, and no path opens a folder picker). Add a folder, or remove one, from the
  chat's ⋯ menu. A chat keeps its folders when it is resumed, forked or
  rewound, and after Nova restarts. Not for remote chats.
- **Diff tab**: every edit as a unified or side-by-side diff with coloured
  syntax, for the session, the working tree, a branch or a commit. A pending edit opens there with
  Accept and Reject on each hunk, and Allow sends only the accepted ones.
  Click a line to comment on it, then send the comments to the agent.
- **Files tab**: click a file to open it beside the list, in syntax colours
  with line numbers. Click in the text to edit it (selection and clipboard
  work; the message box gets the keyboard back with `Esc` or a click outside),
  and `Ctrl+S` saves with the file's own line endings. Buttons above the text
  save, open the file in its default app, show it in File Explorer, and close
  it. An unchanged file follows the agent's edits on its own; with unsaved
  edits, Save asks whether to overwrite the newer file or reload it. Edits to a
  file you close stay until the chat closes. Files over 1 MB and binary files
  only get the open buttons.
- **Terminal tab**: a PowerShell in the agent's folder.
- **Preview tab** (`Ctrl+6`, Windows): a live browser inside the chat, the
  Edge WebView2 that ships with Windows. It opens the chat's dev server by
  itself the first time, taking the newest `localhost` address the Terminal
  tab, a background task or a tool call printed, and you can type any
  address. Back, reload and open-in-browser sit beside the address. The agent
  gets three tools for it: `preview_navigate` opens or reloads a page and
  waits for it to load, `preview_screenshot` returns a picture of the page,
  and `preview_console` returns the page's console messages, failed requests
  and uncaught exceptions since the last read, so it can check its own work.
  The page hides while a menu, tooltip or another card is over it.
- **File cards**: a Word document, spreadsheet, slide deck, PDF or web page
  the agent makes shows as a card under the message that made it and at the
  top of the Files tab, with its type and size. **Preview** opens it in the
  Preview tab: PDFs and web pages as they are, and Office files as a plain
  page of their text, tables and slides (no scripts run, the first 2,000 rows
  of a sheet). **Open** starts the app Windows uses for that file and **Show
  in folder** selects it in Explorer. A web page in the Files list has a
  Source / Rendered choice.
- A chat's ⋯ menu has git (branch, pull request and CI status; commit, new
  branch, open a PR; send failing CI to the agent), the terminal, Claude
  settings and transcript export to Markdown in Downloads.
- **Pull request automation** in a chat's ⋯ menu, for chats Nova runs in a git
  folder, each switch starting from its default under Settings > New agents:
  - **Auto-fix CI**: when the checks on the chat's pull request fail and the
    agent is idle, Nova sends it a prompt naming the failing checks with the end
    of the failed log (`gh run view --log-failed`). One try per commit, at most
    3 per pull request; then it stops, says so in a notice and in the chat, and
    the menu shows "stopped after 3 tries" until the checks pass or you turn it
    off and on.
  - **Auto-merge when green**: once the pull request is open, not a draft,
    mergeable, its checks pass and its reviews and branch protection allow it,
    Nova runs `gh pr merge <number> --squash|--merge|--rebase
    --match-head-commit <sha>` once (the method is the Merge method dropdown in
    Settings). It never uses `--admin`, never merges a pull request from another
    branch and does not retry after a failure; a notice says what happened.
  - **Auto-send review comments**: new unresolved review threads and review
    summaries are sent to the agent as one prompt, quoted as reviewer comments
    with file, line and author. Comments already sent are remembered across
    restarts. **Address review comments** pulls them in now.
  - **Review** sends `/review` and **Security review** sends
    `/security-review` to the chat.
  These need the GitHub CLI (`gh`) signed in.
- **Remote control** in a chat's ⋯ menu lets you continue the chat from the
  Claude app or claude.ai/code. The link is copied when it turns on. `Alt+R`
  turns it on or off for the open chat.
- **Dispatch from phone** in the bar's `☰` menu, or `Alt+D`, starts new agents
  from your phone: it keeps Claude Remote Control running in the bar's folder,
  so an agent you start there from the Claude app or claude.ai/code shows up
  in Nova as a strand. The row shows whether it is on and its tooltip has the
  claude.ai link, which is also copied when it first connects. It comes back
  after a restart and starts again by itself if it stops.
- **Claude in Chrome** lets an agent use Chrome or Edge through the
  [Claude in Chrome extension](https://code.claude.com/docs/en/chrome) (a
  claude.ai sign-in is needed). Turn it on for new agents under Settings > New
  agents, or for one chat in its ⋯ menu; `Alt+B` does the same for the open
  chat, or for new agents when no chat is open. The CLI cannot switch it on a
  running session, so the chat's session restarts once it is idle and carries
  on with its messages, and a line in the chat says so. When an agent asks to
  act on a website, the card shows the site with Allow once, Always allow this
  site (saved as `ClaudeInChromeDomain(site)` in the folder's
  `.claude/settings.local.json`) and Deny. Desktop control (computer use) is
  not offered: the Claude Code CLI has it on macOS only.
- Nova answers `/context`, `/status`, `/cost`, `/mcp` and other slash commands
  itself. `/btw` asks a side question while the turn keeps running, `/rename`
  names the session, and `/mcp login NAME` signs in to an MCP server in your
  browser, with no console window. A chat also shows the output of your `statusLine` command beside
  its stats.
- Agent messages are drawn from their Markdown: headings, bold, italic, lists,
  tables and inline code. A code block gets its own card with a copy button
  and coloured syntax. Click a link to open it in the browser.
- Replies also show Markdown images inline (click one to open it), Mermaid
  flowcharts and sequence diagrams as pictures with a button for the source,
  and LaTeX maths typeset inline and as display equations, with no browser
  engine.
- A file path in a reply, such as `src/main.rs:957` or a Markdown link to a
  local file, is a link that opens the file. It opens at that line when
  `VISUAL` or `EDITOR` names VS Code, Cursor, Windsurf or VSCodium, and in the
  file's default app otherwise.
- `Ctrl+F` in the Messages tab searches the chat and marks every match. The
  counter counts matches, `Enter` steps to the match before and `Shift+Enter`
  to the one after.
- A Jupyter notebook reads as cells with their outputs, not raw JSON: in the
  Tool calls tab for a notebook Read or NotebookEdit, and when opened from the
  Files tab.
- A chat that runs a Workflow or messages teammates gets a **Workflow** or
  **Team** tab, with each phase's agents and every message between them.
- Pin a chat with its pin button or `Ctrl+P` to keep it open while you open
  others. Drag a chat by its title, and drag its edges to resize it; dragging
  the top or bottom edge of a collapsed chat opens its history. Click a chat
  to type in it, and press `Esc` to close it. Pinned chats open again the next
  time Nova starts. An unsent draft comes back when
  the chat reopens, also after Nova restarts.
- Rest the cursor on the status icon, the pin or the chevron of a chat for a
  tooltip.
- A collapsed chat shows one line for the current step. Settings > General
  picks what it shows: the task in progress, the latest tool, file, words or
  error, or nothing.
- Drop files on the window, or paste copied files or a screenshot with
  `Ctrl+V`, to put their paths in the message box. While you hold files over
  the window, a dashed box marks the chat they will land in; with no chat
  open, the prompt bar opens for them. A pasted image is saved as a PNG first
  and shows as a thumbnail above the message box.
- In the message box, `Shift+Enter` starts a new line and continues a `- ` or
  `* ` list. Text you are composing with an input method shows underlined at
  the caret. Settings > General can turn on Vim keys there. `Up` in an empty box brings back your last prompt, also after a
  restart. Double-click a word in a card to select it, and keep dragging to
  select word by word.
- A paste longer than 6 lines or 800 characters folds into a chip,
  `[Pasted text #1 +141 lines]` in the text and **Pasted text · 142 lines**
  above it. The whole paste is sent in its place. `Backspace` after the chip
  or its ✕ removes it, its chevron expands it into the text, and a chat's
  draft keeps its chips when you close the chat.
- `Ctrl+G` opens the message in your default app for `.md` files. Each time
  you save there, the text comes back into the box; the row above it says
  **Editing in your editor**, with **Done** to take the text and stop and
  **Cancel** to put back what you had. Sending or closing the chat stops it
  and deletes the temporary file.
- `Ctrl+Shift+S` puts the draft (text, chips and images) aside and empties the
  box; **1 stashed draft** shows above it. The same keys bring it back, and it
  comes back by itself after your next message is sent. Each chat keeps its own.
- Every text field, the file editor included, has undo and redo: `Ctrl+Z`,
  `Ctrl+Y` or `Ctrl+Shift+Z`, a typed word at a time. With Vim keys, `u` and
  `Ctrl+R` in normal mode. While an agent asks for permission, `Ctrl+Y`
  allows it instead, and `Ctrl+Shift+Z` still redoes.
- Removing a schedule, a connector, an extra folder or a remote, or saving a
  change in Claude Code settings (a rule, a hook, an extra folder there), shows a
  notice with **Undo** for a few seconds; `Ctrl+Z` does the same while no text
  field has anything to undo.
- With **Next prompt suggestions** on (Settings > New agents), Claude Code
  guesses your next message after each turn from the second one on, and it
  shows dimmed in the empty message box. `Tab` or `Right` takes it into the
  box; it is never sent by itself. Claude Code spends a few tokens on each guess.
- The session list (`Ctrl+B`) searches and sorts every session. Its search
  also looks inside every transcript: matching lines show under "In
  transcripts", and picking one opens that session with the words marked.
  `F2` renames the selected session and `Delete`, pressed twice, deletes it.
  Its pin, place, size and fold are kept across restarts. It closes when
  you click elsewhere. Pin it to keep it open, and rest the cursor on a
  session for its status, model and folder. A hovered session has a pencil
  to rename it and a bin that moves its transcript to the Recycle Bin. Like a
  chat, it moves by its header, resizes from its edges and folds with its
  chevron. A session's subagents sit indented under it with their state,
  type, model and run time, running ones first; with more than four, all but
  the first three fold into a "+N more" row. Click one to open its chat, and a search keeps a session
  and its subagents together.
- **Message a subagent**: Nova asks the chat's main agent to pass your
  message on to the subagent word for word, through Claude Code's
  SendMessage tool. A subagent running in the background gets it at its next
  tool call, and a finished one starts again with it. Two ways: the send button on a hovered
  subagent row in the session list (or `Shift+Enter` on a selected row) turns
  the row into a small message box; `Enter` sends, `Esc` closes. Or start a chat
  message with `@` and the subagent's name: typing `@` lists the chat's
  subagents with their type and state, then the folder's files. Spaces in a
  name are written as hyphens (`@Write-the-bucket-tests check the edge
  cases`), and case does not matter. A name that matches no subagent sends
  the message unchanged. The chat shows it as "to NAME: your text". This
  works only in Claude chats Nova runs, and only once Claude has given the
  subagent's id (a subagent that failed to start has none); the row's
  tooltip says when it cannot.
- **Needs you**: when an agent waits for a permission, an answer to a question or a plan approval, a bell with their count appears at the right end of the bar (it gives way first when the bar is narrow). Rest the pointer on it to see which agents and why; click it or press `Alt+U` to open them one after another.
- **Background tasks** (`Ctrl+J`, or the bar's `☰` menu) lists each agent's
  running tasks, with their live output and a button to stop them.
- **Scheduled prompts**: `/schedule every 30m PROMPT`, `/schedule 2h PROMPT`
  or `/schedule daily 09:00 PROMPT` starts a new agent with that prompt on a
  timer, in the folder and with the model, effort and permission mode in use
  when you set it. The clock on the bar, or `/schedule` alone, lists them
  soonest first, each with a button to remove it. They run while Nova is
  open, the tray included. A run missed while Nova was closed is skipped,
  unless **Run missed schedules** is on under Settings > New agents: then it
  runs once when Nova opens.

### External sessions

- Claude Code sessions started in a terminal show up as strands, read-only
  while they run.
- Once idle, send a message to resume one inside Nova. A message sent while it is
  still busy is queued and sent once it is idle.

> [!NOTE]
> Resuming forks the session. The original transcript is left untouched.

### SSH and WSL

- Settings > New agents > **Remotes** keeps a list of other machines: an SSH
  target (`user@host` or a host from your ssh config, with an optional port)
  or a WSL distro (picked from `wsl.exe -l`), each with a name and a default
  folder. Add, edit and remove them there.
- The bar's folder menu lists each remote as **On <name>…**. Pick one, type
  the folder on that machine (the default is filled in) and press Enter. New
  agents then start there, and the bar, the chat card and the session rows
  name the machine, as in `api (devbox)`.
- Everything for that agent runs on the machine: the chat (the remote
  `claude`, through `ssh` or `wsl.exe`), git status and the Diff tab, the
  Terminal tab (an interactive login shell in the folder) and the Files tab,
  which reads and saves files there and keeps the 1 MB and binary rules.
  Sessions on a remote show up as strands and resume there.
- SSH uses the Windows `ssh` with your keys, agent, config and known_hosts, as
  your terminal does. For a host Nova has not met, the Remotes card shows the
  host key fingerprint and asks whether to trust it. Turn on **Ask for a
  password** for a remote without keys: Nova asks once per run, keeps the
  password in memory only and never saves it. A refused password is not tried
  again; Nova asks once more and says why.
- When the remote has no `claude`, or it is signed out, the Setup card for that
  remote offers to install it with Anthropic's script
  (`curl -fsSL https://claude.ai/install.sh | bash`, only when you click) and
  to sign in there.
- When the connection drops, the chat says so; send a message to resume the
  session on that machine.

> [!NOTE]
> On a remote, `--add-dir` folders and the worktree option are left out, Claude
> in Chrome is off (it drives this PC's browser), and only `CLAUDE_CODE_*`
> environment variables go along. Images reach a WSL agent through `/mnt/c`,
> but not an SSH one. `#` lines and Show in Explorer work for WSL folders only,
> through `\\wsl.localhost`. Rewind needs the transcript on this PC, so it does
> not work for remote sessions, and other providers' CLIs run on this PC only.

### Alerts

- Windows notifications from "Nova" and a taskbar flash when an agent needs
  permission, asks a question, finishes or stops with an error. The title is
  the chat's name; the text says what happened: the tool and its command, file
  or URL, the question, the first lines of Claude's reply with how long the
  turn took, or the error.
- A permission notification has **Allow** and **Deny** buttons that answer
  that request, even while Nova is hidden in the tray. A click on any
  notification shows Nova and opens the chat.
- Notifications stay in the Windows notification centre after Nova quits. A
  click then starts Nova and opens the session; Allow or Deny opens it and
  says the agent stopped with Nova, so send a message to carry on.
- A chat's notifications are removed once you open it, and a permission
  notification is removed when the request is answered in Nova.
- Turn off **Notifications** in Settings > General to stop them. Nova
  registers itself for notifications under
  `HKCU\Software\Classes\AppUserModelId\joezhuo2.Nova` and the `nova-toast:`
  link type; the uninstaller removes both.

### Settings

- The gear on the bottom bar, or `Ctrl+,`, opens Settings. Its search field
  (`Ctrl+F`) filters the rows of every tab.
- **General**:
  - **Reduce motion** holds the strands still and drops the decorative
    animation. It follows the Windows animation setting until you change it.
  - **Frame rate** caps how often Nova draws: 15, 30, 60, 120 or 240 fps, or
    **Adaptive** (the default), which draws at 60 fps while agents work, 15 fps
    while nothing moves, and at the display rate while you interact or zoom in
    close. A cap above your display's refresh rate draws at the display rate.
    Motion moves at the same speed at every choice. Configs that turned the old
    **Adaptive frame rate** switch off now read as 240 fps.
  - **Notifications** shows a toast and flashes the taskbar when an agent
    needs permission or finishes. **Alert sound** plays the Windows sound
    with each toast.
  - **Hover tooltips** shows the card when you point at a strand (`Alt+H`).
  - **Empty scene hint**, **Cursor trail**, **Auto update** and **Launch at
    login**, which starts Nova in the tray when you sign in to Windows.
  - **Vim keys in the message box**: `Esc` leaves insert mode, and normal
    mode has `h j k l w b e 0 ^ $ gg G`, `i a I A o O`, `x`, `dd`, `dw`, `D`,
    `cc`, `cw`, `C`, and `u` and `Ctrl+R` to undo and redo. A second `Esc`
    stops the agent or closes the chat.
  - **Keep the PC awake while agents work** stops the computer from going to
    sleep for as long as an agent is working; the screen can still turn off.
    macOS runs `caffeinate` for it and Linux `systemd-inhibit`.
  - **Hold notifications while an app is full screen** (Windows) and **Quiet
    hours**, typed like `22-7` or `22:30-07:00`, hold notifications back.
    When the quiet time ends they arrive as one notification that lists them;
    a single held one arrives as itself, buttons included. One for a chat you
    opened or a request you answered in the meantime is dropped.
  - The fade time of finished strands, the most strands in the scene, the
    current step line, and a strand colour for each model.
- **Hotkeys**: click a row and press new keys to rebind it. The `[hotkeys]`
  table in `config.toml` can set them too.
- The bar's `☰` menu opens **Claude Code settings**, which edits
  `settings.json` at user, project and local level. Its pages: **General**
  (model, effort, permission mode, output style, the command sandbox),
  **Permissions** (allow, ask and deny rules), **Environment** (variables) and
  **Subagents** (create and edit them).
- **Permission rules**, in the bar's `☰` menu, holds Nova's own deny, ask and
  allow rules, checked against every provider's permission requests before one
  reaches you. Deny wins over ask, and ask over allow. A deny answers the
  provider and leaves a line in the chat that names the rule; an allow answers
  at once and marks the tool row. A pattern is written like Claude Code's:
  `Bash(cargo test:*)`, `Edit(src/**)`, `Read(~/.ssh/**)`,
  `WebFetch(domain:example.com)` or `mcp__github__*`, and a rule counts
  everywhere or in one folder. A command made of several parts is allowed
  only when every part matches an allow rule. **Always allow** on a request
  also saves a Nova rule for that folder. Nova only sees what a provider asks
  about, so a provider's own auto mode or allow rules skip these rules: they
  are a convenience, not a sandbox. They are apart from the Claude Code rules
  in `settings.json` and live in `%APPDATA%\nova\rules.toml`.
- **Connectors**, also in the bar's `☰` menu, lists every MCP server and
  claude.ai connector the `claude` CLI knows for the open chat's folder, each
  as connected, needs sign-in, failed or off. Switch one on or off for that
  folder, remove one you added (its scope shows: user, project or local), and
  sign in with **Sign in**: your browser opens and no console window appears.
  Add a server by hand with a name and its URL or command, pick from a short
  list (Slack, Notion, Linear, Sentry; GitHub links to its token guide; Gmail,
  Google Drive and Google Calendar open claude.ai, where they are turned on),
  or search the public MCP registry and add a remote server from it.
  Click a server (or press Right) to unfold its tools, each with a switch:
  off adds a deny rule `mcp__<server>__<tool>` to your user
  `~/.claude/settings.json`, on removes it, and **All off** / **All on** does
  the whole server with `mcp__<server>__*`. A tool denied in the project or
  local settings shows locked with the rule that turns it off. New chats follow
  the switches; restart a running chat. The tool list comes from starting the
  servers once in a hidden `claude` (no tokens, no saved session).
  **Server logs** under the tools shows the newest lines the CLI wrote for that
  server in this folder (`%LOCALAPPDATA%\claude-cli-nodejs\Cache\<folder>\mcp-logs-<server>\`),
  refreshed while open, with **Show folder** to open it in Explorer. Switches
  and logs are off for SSH and WSL folders.
  With Settings > New agents > **Share MCP servers and skills with every CLI**
  on (off by default), a user server's row gets a **Share** chip that writes
  it into the config file of each other provider CLI that is on (Codex,
  opencode, Kiro, Copilot, Gemini, Qwen, Antigravity), leaving the rest of the
  file as it was, and shows how many CLIs have it. **Take back** removes only
  what Nova added, and never an entry you changed since.
- **Setup**, also in the bar's `☰` menu (its line there shows the installed
  CLI version), walks through Install, Sign in and Done. **Install** runs
  Anthropic's installer (`irm https://claude.ai/install.ps1 | iex`) in a
  hidden PowerShell and shows its last lines; a failure shows the error and
  **Retry**. **Sign in** runs `claude auth login` with no console window: your
  browser opens, and if the page shows a code, paste it into the card.
  `/login` and the bar's sign-in button open the same step. Done shows the
  installed and the newest version; **Update** runs `claude update` hidden.
  Nova never updates the CLI by itself. Starting an agent while the CLI is
  missing opens the card.
  Each other provider that is on in Settings > Providers has a row under
  these steps that says whether its CLI is installed and signed in, with
  **Download** and **Sign in**, and shows the CLI's version. When its npm
  package or its own update check names a newer version, the row says so and
  **Update** runs the CLI's own update command hidden (`codex update`,
  `kiro-cli update`, `opencode upgrade` and so on; Gemini is reinstalled from
  npm). Antigravity has no way to ask, so its **Update** is always there.
  **Check again** looks all of them up again.
- **Memory**, also in the bar's `☰` menu and opened by `/memory`, lists every
  memory file the CLI loads, grouped by level with a line on when each loads:
  the organization's `CLAUDE.md` (read-only), your `~/.claude/CLAUDE.md` and
  `~/.claude/rules`, `CLAUDE.md` files in the folders above the project, the
  project's `CLAUDE.md`, `.claude/CLAUDE.md` and `.claude/rules`,
  `CLAUDE.local.md`, and the auto memory notes (`MEMORY.md` and its topic
  files, following `autoMemoryDirectory`). The project is the open chat's
  folder, else the bar's; the scratch folder has none. Files a `@path` line
  imports are listed under it. Click a file to edit it beside the list
  (`Ctrl+S` saves). A missing level shows **Create**; rules and auto memory
  have **New file**. Rules and notes can be deleted (click twice; the file
  goes to the Recycle Bin); `CLAUDE.md` files cannot. `/memory` opens the
  card with the chat's `CLAUDE.md` selected.
  With Settings > New agents > **One instructions file for every CLI
  (NOVA.md)** on (off by default), the User and Project levels start with a
  `NOVA.md` row. **Adopt** makes it from the instruction files already there
  without changing a byte of them. From then on a save of `NOVA.md` writes
  `CLAUDE.md`, `AGENTS.md` (Codex, opencode, Grok), `GEMINI.md` (Gemini,
  Antigravity), `QWEN.md`, Copilot's `copilot-instructions.md` and Kiro's
  `steering/nova.md` for the providers that are on. Text between
  `<!-- nova:only codex,gemini -->` and `<!-- nova:end -->` goes only to the
  CLIs named. A line that holds only an import (`@notes.md`) is written out
  as that file's text in every file but `CLAUDE.md` and `QWEN.md`, because
  only Claude Code, Gemini and Qwen read imports themselves. A file changed outside Nova is never overwritten: its row offers
  **Take** (bring the change into `NOVA.md`) and **Overwrite**.
- **Projects**, also in the bar's `☰` menu, lists folders you keep as
  projects. **Add a folder as a project** picks an existing folder; **New
  project** takes a name and creates `Documents\Nova\<name>`; its **Folder**
  button picks another parent folder, which Nova remembers. Opening a
  project sets the bar's folder and its defaults, and shows five tabs:
  **Instructions** edits the folder's `CLAUDE.md`, **Pinned files** lists
  files sent as `@path` mentions with the first message of every new chat in
  that folder, **Memory** lists every memory file for it and edits, creates and deletes them in the tab, as the Memory card does, **Defaults** sets its
  model, effort and permission mode, and **Sessions** lists its past chats.
  Projects live in `config.toml`; **Remove** only forgets one (with Undo) and
  never touches its folder.
- **Skills and plugins**, also in the bar's `☰` menu, has four tabs.
  **Skills** lists your skills (`~/.claude/skills`), the project's
  (`.claude/skills` in the bar's folder) and, read-only, the ones installed
  plugins bring, each with the name and description from its `SKILL.md`; a
  broken one says what is wrong. Click a skill to list its files and edit any
  of them in the card (`Ctrl+S` saves). **Create a skill** takes
  `name: what it does and when to use it` (lowercase letters, digits and
  hyphens), writes `<name>/SKILL.md` with a starter body in the scope its chip
  shows (User or Project) and opens it. **Delete this skill** asks once more,
  then moves the whole folder to the Recycle Bin. **Plugins** switches each
  plugin on, off or back to not set at user, project or local level, searches
  the marketplaces to install one, and has **Update** and **Uninstall** (asks
  once more) on each installed plugin and **Update all plugins**; they run
  `claude plugin` hidden and show progress and errors on the row.
  **Marketplaces** lists each marketplace with its source and plugin count,
  with **Update** and remove (asks once more); click one to browse its plugins
  and install them. **Add a marketplace** takes a GitHub `owner/repo`, a git or
  https URL, or a folder path. **Hooks** edits the hooks in user, project and
  local `settings.json` (`Event Matcher = command`). New chats pick up the
  changes. A remote folder shows only this computer's skills and plugins.
  With **Share MCP servers and skills with every CLI** on, each of your
  skills has a **Share** chip that copies its folder into the skills folder
  the other provider CLIs read, and **Take back** removes the copy.
- `/logout` asks once more in the Setup card, then runs `claude auth logout`
  with no console window.
- `/doctor` opens the **Doctor** card. It checks, off the UI thread, the CLI and
  its version, whether an update is out, the sign-in and its method, whether
  the user, project and local `settings.json` parse, the MCP servers' state,
  Git and the GitHub CLI, and Nova's own `config.toml`. Each check shows ok, a
  warning or a problem with a one-line fix. Below them is the text the CLI's
  own `claude doctor` prints, run hidden. **Run again** (or `Enter`) checks
  everything again. For a folder on a remote, only this PC is checked.
- **Release notes**, in the bar's `☰` menu or `/release-notes`, has two tabs.
  **Nova** shows the changelog built into this version, newest first, with the
  running version marked. **Claude Code** shows the newest entries of the
  CLI's `CHANGELOG.md` from github.com/anthropics/claude-code (up to 25
  versions or 120 KB), with the installed version marked. It is downloaded once a day into
  `%APPDATA%\nova\claude-changelog.md`; offline, the saved copy shows, or a
  line with **Retry**. Links open in the browser only when clicked.
- **Send feedback** in the bar's `☰` menu, `/feedback` or `/bug` opens a new
  issue on Nova's GitHub page in your browser, filled in with the Nova,
  Windows and Claude CLI versions and an empty "What happened" section; text
  after the command becomes its title. Nothing else goes in the link: no
  paths, folders, session names, account or transcript. You review and submit
  it there.
- `/vim` turns Vim keys in the message box on or off.

### Usage and tray

- The bottom bar shows usage as two rings, the 5-hour window inside and the
  week outside. Each turns yellow past 60%, pale orange past 75% and red past
  90%. Rest the pointer on a provider's rings for its limits with their time to
  reset, Fable usage and credits; a click keeps that panel open, and a click on
  another provider's rings switches it to theirs.
  Past 60% the higher of the two percentages shows beside the rings, one number
  for each provider's set; Settings > Providers > **Usage numbers on the bar**
  turns it off, and **Provider letters on the bar** hides the C and K marks
  that say which set of rings is which (the hover panel still names them).
  When the bar is narrow the numbers go first.
- Codex and Kiro report their own usage, so when one is on in Settings >
  Providers it gets its own rings beside Claude's, marked with its initial:
  Codex's rate-limit windows (for example 5h and 7d, or 30 days on the free
  plan) and Kiro's plan credits until the billing reset. They refresh once a
  minute while one of that provider's chats works, and once more a minute
  after its last turn; Claude's rings and credits do the same. opencode, Copilot, Gemini,
  Qwen, Antigravity and Grok give Nova no usage limits, so they get no rings. Settings > Providers >
  **Usage rings on the bar** picks side by side (the default) or one set at a
  time, where a click shows the next provider and `Shift`+click opens the
  details of the one shown.
- **Usage history**, in the bar's `☰` menu and opened by `/stats`, charts
  the tokens of every Claude Code session on this computer: per day for the
  last 7 or 30 days, or all time per week or month, stacked by model. Below
  are the session and message totals and a table of projects (folder name,
  sessions, tokens, share), busiest first. Hover a bar or a row for exact
  numbers. Tokens are input, output and cache writes; cache reads are counted
  apart so they do not drown the rest. There are no dollar amounts. Nova reads
  the transcripts under `~/.claude/projects` (subagents included, each message
  counted once) in the background and keeps what it read in
  `%APPDATA%\nova\usage-history.txt`, so the next open only reads files that
  changed. Sessions on SSH and WSL machines are not counted.
  Sessions of Gemini, Copilot, Grok, opencode, Kiro and Antigravity are
  counted too, read from each CLI's own files (Kiro and Antigravity record no
  token numbers). A **By provider** section shows each provider's share of
  sessions with, where Nova saw them, its auto-fix CI pass rate and the diff
  hunks you accepted. Those outcomes are kept as one line each in
  `%APPDATA%\nova\outcomes.log`.
- **Create insights report** in that card, or `/insights`, runs Claude Code's
  own `/insights` in the background (`claude -p /insights`) and opens the
  report it writes under `~/.claude/usage-data` in your browser. It uses
  tokens from your plan and can take a few minutes.
- Close hides Nova to the tray, and agents keep running. Quit asks first if
  agents are running.
- Opening Nova again while it runs shows the window that is already open.
- `Ctrl+Alt+N` shows or hides Nova from anywhere in Windows.
- Right-click the tray icon for Show, the update item and Quit. **Up to
  date** checks GitHub for a new release. **Update found** downloads the
  installer, closes Nova and installs it. A download button also shows beside
  the gear when an update is found, and the More menu's **Check for updates**
  row does the same as the tray item.
- Nova follows the Windows text size and contrast theme settings.

> [!TIP]
> Usage numbers refresh while an agent launched from Nova is running.

## Controls and shortcuts

Every shortcut with a row in Settings > Hotkeys can be changed there.

`Ctrl+K` opens the command palette: one search box over every More menu row,
the open chat's own menu, every setting, hotkey and session. Type a few
letters, pick with the arrow keys and press Enter; it runs the same thing the
menu row, hotkey or setting would. With nothing typed it lists what you ran
last, then the rows by group. Each row shows its hotkey at the right.

| Action | Input |
|---|---|
| Orbit | Drag, or arrow keys |
| Zoom | Scroll, or `+` and `-` |
| Open prompt bar | Click the nucleus, start typing or pasting (`Ctrl+V`), or `/` |
| Open a strand | Click it, or `Alt+N` to select and Enter |
| Cycle strands | `Alt+N` and `Alt+Shift+N` |
| Reach the bottom bar | `Tab` or `F6`, then arrows or `Tab` |
| Move through a card's controls | `Tab` and `Shift+Tab` (or `F6` first); `Enter` or `Space` presses, `Esc` leaves |
| Expand the card | Chevron, or `Alt+Z` |
| Messages, Tool calls, Files, Diff, Terminal, Preview, Context | `Ctrl+1` to `Ctrl+7` |
| Next or previous tab | `Ctrl+Tab`, `Ctrl+Shift+Tab` |
| Send | `Enter` |
| Queue a message until the agent is idle | `Ctrl+Enter` |
| Search earlier prompts | `Ctrl+R` |
| Write the message in your editor | `Ctrl+G` |
| Put the draft aside or bring it back | `Ctrl+Shift+S` |
| Undo, redo in a text field | `Ctrl+Z`, `Ctrl+Y` or `Ctrl+Shift+Z` |
| Undo a removal while its notice shows | `Ctrl+Z`, or **Undo** on the notice |
| Take the suggested next prompt | `Tab` or `Right` in the empty box |
| Search the chat | `Ctrl+F` in the Messages tab |
| Save the file open in the Files tab | `Ctrl+S` |
| Close that file | `Esc` while its text has the keyboard |
| Pin or unpin the chat | `Ctrl+P` |
| Close the chat | `Esc`, or click outside it unless it is pinned |
| Allow a permission | `Ctrl+Y` while one is asked |
| Deny a permission | `Ctrl+N` |
| Stop a working agent | `Ctrl+.`, or `Esc` in its chat |
| Export the chat's transcript | `Ctrl+E` |
| Remote control on or off | `Alt+R` |
| Dispatch from phone on or off | `Alt+D` |
| Claude in Chrome on or off (the open chat, else new agents) | `Alt+B` |
| Dictate into the message box | `Alt+V` |
| Voice chat with the open chat on or off | `Alt+Shift+V` |
| Send a prompt to a new cloud session | `Alt+K` |
| Teleport the open cloud session into a local chat | `Alt+T` |
| Hand the open chat off to a fresh chat with its summary | `Alt+G` |
| Use the bar's model, not the workflow rule, for the next chat | `Alt+W` |
| Auto-fix CI, Auto-merge when green, Auto-send review comments on or off (the open chat, else new chats) | `Alt+Shift+F`, `Alt+Shift+M`, `Alt+Shift+C` |
| Address review comments | `Alt+C` |
| Review, Security review | `Alt+Shift+R`, `Alt+Shift+S` |
| Next model, effort, permission mode | `Alt+M`, `Alt+E`, `Alt+P` |
| Next recent folder | `Alt+F` |
| Hover tooltips on or off | `Alt+H` |
| Session list | `Ctrl+B` |
| Rename or delete the selected session in the list | `F2`, `Delete` twice |
| Background tasks | `Ctrl+J` |
| Open the next agent that needs you | `Alt+U` |
| Settings | `Ctrl+,` |
| Command palette | `Ctrl+K` |
| Start a chat from any app | `Ctrl+Alt+Space` |
| Move the window | Drag the top strip, away from strands |
| Show or hide Nova | `Ctrl+Alt+N`, from any app |
| Message the subagent selected in the session list | `Shift+Enter` |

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

## Privacy

- Nova keeps no session data of its own. On launch it rebuilds strands from
  Claude's transcripts.
- Tokens are never logged or sent anywhere but Anthropic, and the session
  `.key` files are never read.
- Settings live in `%APPDATA%/nova/config.toml`.
- An SSH password you type stays in Nova's memory until Nova quits or the
  server refuses it. It is never written to `config.toml`, logs or notices and
  never put on a command line; `ssh` gets it from Nova over a local
  connection that only answers with a per-run token.
- Each chat Nova starts on this PC gets Nova's own tools: the Preview tab's
  three, and the chat-to-chat ones while Chats can call other chats is on.
  They reach Nova over a connection on this PC only (127.0.0.1) with a token
  for that chat alone, which ends when the chat does. A chat started with the
  switch off can only use the preview tools.
- The Preview tab is an Edge WebView2 with its own profile in
  `%APPDATA%\nova\webview`, separate from your browser. A screenshot the agent
  takes is saved in your temp folder and sent to the model like any image.
- Dictation and voice chat turn speech into text with a Whisper model that
  runs on this PC; no audio leaves it. The model is downloaded once from
  huggingface.co. The microphone is open only while the mic button shows the
  listening orb. Voice chat reads replies with the Windows voice, also on
  this PC.
- Dispatch from phone runs `claude remote-control`, so sessions started from
  your phone run on this PC in the bar's folder with the bar's permission
  mode.
- An image a reply names by a web address is downloaded from that address.
- A cloud session runs on Anthropic's servers: Claude Code uploads the
  folder's repository to start it, as `claude --cloud` does in a terminal.
- Diff tab comments and card sizes are saved in `%APPDATA%/nova`.
- Shared memory files stay in the project's `.nova/context` folder. Nova's
  permission rules (`rules.toml`), the outcome log (`outcomes.log`), and the
  records of what Nova shared or wrote for other CLIs (`shared.json`,
  `instructions.json`) are in `%APPDATA%/nova`; the two records hold
  fingerprints, not the contents of a server's settings.
- Continuing a chat on another provider sends that chat's messages to the
  provider you pick, or to the next one in your list when the switch is on.
- Usage history reads the session files of the other provider CLIs on this
  PC and sends nothing.
- Release notes download Claude Code's public changelog and send nothing about
  you. Feedback only opens a link in your browser; nothing is sent until you
  submit the issue on GitHub.

## Project layout

```
src/
  agents/    agent model, CLI driver, transcript watcher, usage
  scene/     camera, strand simulation, stars, nucleus, picking
  ui/        glass panels, text, lists, popups, bars, hover card
  platform/  window chrome, tray, toasts, taskbar flash, paths
  main.rs    event loop, app state, frame pacing
docs/        design, architecture, milestones
assets/fonts Inter and Literata (SIL OFL), Nova Icons (a subset of Fluent UI System Icons, MIT); licences beside them
```
