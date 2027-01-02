# Features

Everything Nova does, in detail. The short list is in the [README](../README.md),
and every shortcut is in [hotkeys.md](hotkeys.md).

[What you see](#what-you-see) • [Launch agents](#launch-agents) • [Inspect and talk](#inspect-and-talk) • [External sessions](#external-sessions) • [SSH and WSL](#ssh-and-wsl) • [Alerts](#alerts) • [Settings](#settings) • [Usage and tray](#usage-and-tray) • [Projects](#projects)

## What you see

- **Strands**: each agent is one strand leaving the nucleus. Colour shows the
  model (Fable gold, Opus orange, Sonnet pale blue, Haiku ice white, grey if
  unknown), and length shows how much of the context window is used. Settings >
  Visual has a colour row for each model in the model list.
- **Activity**: a bright pulse runs along the strand on each tool call.
- **Numbers count**: a number that changes while you look at it counts to its
  new value in about half a second: usage and limits, context and tokens, cost
  and time estimates, tool, file, line and result counts, badges, the
  dashboard, usage history, system figures and settings. Opening a chat, a
  card or another period shows its numbers at once.
- **Tip label**: a short title, without the paths of the files attached to
  the first message, and a status: `working`, `waiting`,
  `needs permission`, `done` or `error`. A chat started in a work mode (Fast,
  Persistent, Eco, Feather or Ultracode) since Nova opened shows that mode's icon after
  its title. The tip glows amber when the agent
  needs you, and red on an error.
- **Grouping**: a subagent is a thinner strand branching off its parent. A
  Kiro CLI run that a Claude Code chat starts from its shell
  (`kiro-cli chat --no-interactive`) is a subagent of that chat too, with its
  steps, edits and context, and Kiro's usage ring refreshes when it ends.
  Strands from the same project folder cluster together under a faint label.
- **Lifetime**: a finished strand, or one whose chat waits for you, dims and
  fades away after about 10 minutes. A waiting chat stays open in the session
  list, and its strand returns when it works again.
  Settings > Visual sets the time, or never, and can limit how many strands
  the scene shows. The time counts from the session's last message, so an old
  session does not come back when Claude Code rewrites its transcript file.
- **Nucleus**: pulses with total activity, shifts toward red as the 5h limit
  fills, and flares when you launch an agent.
- **Stars**: one blinks now and then. Settings > Visual turns that off and sets
  how many stars there are.
- **Cursor**: stars lens around it, and strands bend away from it.

### Progress timeline

When an agent keeps a todo list (Claude's `TodoWrite`, or `TaskCreate` and `TaskUpdate`), the chat shows it as a row of dots just above the stats row, in Orbit and Console alike, and it stays put while the messages scroll. A chat with no todos and no goal shows nothing.

- Pending is a hollow gray dot, in progress is a white dot that breathes while the chat works, done is a solid gray dot. A step that is in progress shows amber while the chat waits for a permission or an answer, and red when the turn ended in an error; Claude only reports pending, in progress and done, so these two come from the chat.
- Hover a dot for the step number, its state and its full text. Click it to scroll the messages to where that step went in progress.
- Dots slide, change colour and fade in and out as the list changes, and always share the same width. When an agent starts a fresh list after finishing one, the finished list squeezes together to leave room for the current one.
- The small icon at the left end folds the row into itself and brings it back. Reduce motion in Settings jumps instead of animating and stops the breathing.
- **Plan timeline** in Settings > Behaviour, off by default, makes new Claude chats write a plan: Nova turns on Claude Code's todo tool, which newer models do not get by themselves, and adds a line to the system prompt asking for a plan in `TodoWrite` for any task of more than two steps. An agent that keeps a todo list on its own shows the timeline either way.

### Goals

`/goal all tests pass and the page loads in under 1 second` tells an agent what done means. It works in a chat, or as the first message of a new one, with every provider. The agent checks its work against the goal before it ends a turn, and Nova sends it on until the goal is met or it needs a decision from you.

- The goal has one row above the timeline: the text, its state (working with the round, met, needs you, or paused with the reason), and buttons to edit it, pause or go on, and end it. Rest the cursor on it for the full text and what proved it.
- `/goal` alone, or the pencil, puts the goal back in the message box to change it; a draft you had there is stashed and comes back. An edit counts from the next check, and Nova tells the agent what changed. `/goal clear` ends the goal. A goal can have at most 4,000 characters.
- The agent reports through a `goal_report` tool Nova gives each chat: met with the evidence, not met with what is left, or a question for you. A chat that cannot have the tool, such as one on another machine, ends its reply with a `NOVA GOAL` line instead.
- It pauses when you press stop, on an error or a usage limit, when the agent ends two turns without a report, when the same work is left three rounds in a row, and after 25 rounds. The play button goes on. With **Continue a chat when its usage limit resets** on, a limit only makes it wait.
- While a permission, question or plan card is open, or subagents or background tasks run, it waits. A task that never ends, such as a dev server, holds it for ten minutes at most.
- A message you send is answered first, then the goal goes on. When the goal needs you, your next message is the answer.
- A fork starts without the goal; the chat it came from keeps it.
- If the agent cannot start, `/goal ...` comes back in the message box and the goal does not run; Enter tries again. A draft you had there is stashed.
- A goal is saved with its chat. After a restart it is paused until you press play.
- You are notified once, when the goal is met, pauses by itself or needs you, under the notification settings for finished chats and questions. Rounds stay quiet.
- The progress timeline shows each round as a dot after the todos, with what was left in its tooltip.

### Time estimates

**Time estimates** in Settings > Behaviour, off by default, lets an agent say how much working time it still needs for everything you asked. Rest the cursor on the time of the last message in the chat's stats row to see it, when it was last updated, and the total time the agent has spent on the chat. The time spent shows with the switch off too.

- Nova gives the chat a `time_left` tool and adds a line to its prompt that asks for an estimate at the start of a longer task and when the picture changes. A quick answer gets none, and the tool never asks for permission unless one of your permission rules says so.
- The number is the agent's own working time, with the subagents it runs itself. A chat that started other chats shows one total: its own estimate plus the latest one of each of those chats that still works.
- An estimate goes away when the turn ends or the chat stops. A coordinator that waits for its chats shows what those still need.
- It works in chats started or resumed while the switch is on, with every provider, but not in folders on another machine.
- On a narrow card the estimate is the first thing left out, so it never moves anything else off the row.

### Console layout

Nova has three layouts. **Orbit** is the space scene above, and
[Vault](#vault-layout) shows your notes. **Console** has the same features as
Orbit: it is a flat, warm dark grey window laid out like a desktop
chat app, with no scene, glass, bloom or cursor lens. Slides, fades and folding
rows stay, and so does the thinking orb.

- **First start**: a new install asks which layout to use before anything
  else: three preview tiles, with Orbit already selected. The
  arrow keys or a click choose, the window behind shows the layout in focus,
  and Enter continues. It is not asked again, and never of an install that
  already has a `config.toml`.
- **Switching**: Settings > Visual > **Layout**, `Alt+Shift+O` for the next one,
  or "Switch between the Orbit, Console and Vault layouts" in the `Ctrl+K` palette.
  The switch is live: the session list and the open chats slide to their new
  places while the scene fades, and the choice is kept in `config.toml` as
  `layout`.
- **Theme**: Settings > Visual > **Theme** is Dark (the default), Light
  or Follow system, or press `Alt+Shift+T` to switch between dark and light.
  Light is a warm off-white over the whole Console window: cards, menus,
  dialogs, code, diffs, the terminal, diagrams and charts. Pictures, the
  Preview page and strand colour swatches keep their own colours. The new look
  opens as a circle from the row you clicked, or from the middle of the window
  for the hotkey and a system change; with reduced motion it switches at once.
  Orbit and Vault are always dark. Kept as `theme` ("dark", "light" or "system").
- **Zoom**: `Ctrl+=` and `Ctrl+-` make everything in Console larger or smaller
  in steps of 10%, from 50% to 200%, and `Ctrl+0` goes back to 100%; a short
  notice says the new size. Settings > Visual > **Zoom** takes a typed
  number. A window too small for the zoom you chose shows as much of it as fits
  and grows back with the window. Orbit is not zoomed. Kept as `zoom`.
- **Session list**: a card down the left edge, from the top of the window to
  the bottom; the bar sits beside it, or under it when the window is too
  narrow for both. Chats are grouped by project folder, with the folder names
  in semibold and the chats indented under them,
  and a click on a folder's row folds it. **Active work** at the top lists the
  chats that are running now, or waiting on you in the middle of a turn, with
  their folder's name at the right. A chat goes back under its own folder a few
  seconds after it stops. Orbit's list has this group too while it groups by project. A chat stays under the folder it
  started in when its agent moves to a git worktree or another folder, and a
  session started in a worktree is listed under the main repository's folder.
  Its tooltip shows the folder it works in now. Drag a folder's row up or down to
  reorder the folders (the order is saved), or right-click it for **New chat
  here**, **Open the folder**, **Copy its path**, **Fold it**, **Move to
  top**, **Move up**, **Move down**, **Move to bottom** and **Archive**. Folded and
  unfolded rows are the same after a restart. **Archive**, also a button on a folder's row
  while you rest on it, hides the folder, its subfolders and all their
  sessions and strands. Only a session that failed or needs permission still
  shows. The **Archived folders** group at the end of the list, shut until you
  open it, holds each archived folder with its sessions, and its subfolders with
  theirs; rest on a folder there for its **Unarchive** button. The eye button
  shows archived folders in their usual places instead, dimmed, with **Unarchive**, and
  a new chat in the folder or below it brings the whole folder back. Each folder lists its 5 newest main
  chats, then **Show N more**. The list holds every saved session, not only
  the ones in the scene: **Finished strands fade after** and **Most strands in
  scene** do not apply to it. A session that is no longer in the scene shows
  how long ago it was last used and opens on a click. Only folders you use get
  a group: ones you picked or added in Nova, and ones where you started a
  session yourself. A session that an agent started in a folder of its own, such
  as a test or temporary folder, sits under the session that started it, in a
  row with the folder's name and its count of chats that a click unfolds. When
  Nova cannot tell which session started it, it goes in one **Temporary
  folders** group at the end, with the chats from temporary and scratch folders.
  Unless you picked the folder in Nova, chats in a repository's build or tool
  folder (such as `target` or `node_modules`) are listed under the repository,
  and so are those of a removed folder beside it whose name starts with the
  repository's name and a dash, as worktrees are often named. Nova does not look
  inside WSL folders for this, because that would start WSL, so there it goes by
  the names of the folders in the list alone. On Windows, two spellings of one
  folder are one group. Nova
  reads each session's folder and first message once and keeps them while it
  runs: the first read starts when Nova starts, in either layout, and rows
  come in as each project is read, under a **Loading past sessions…** row
  until it ends. Then it looks for new sessions about once a minute. The
  number beside **Sessions** counts every session in the list. Subagents stay folded
  under their chat as **Show N subagents** until you click that row. Rows slide
  open and shut when a folder, **Show N more** or **Show N subagents** is
  clicked. The `+` at the right end of a folder row starts a new chat in that folder;
  drag it onto the panes to choose where the chat goes. `Ctrl+B` or
  the button at the left of the caption strip hides and shows the whole list.
- **Back, forward and reopen**: three buttons beside the session list button.
  The first two (`Ctrl+←` and `Ctrl+→`) go to the chat you had open before and
  after this one, up to 50 back; the third (`Ctrl+Shift+T`) reopens the chat you
  closed last, beside the open ones, up to 20 back. A button with nowhere to go
  is dim. While the text box has text, the arrow keys move by word there. Both
  lists start empty with each start of Nova. Change the keys in Settings > Hotkeys.
- **Chats**: a click on a session opens it as a pane in place of the pane in
  use. Drag a session from the list onto a pane to split the view: the left,
  right, top or bottom edge of the pane makes room for it there, and the middle
  replaces the chat there. Drag an open pane by its title to move it the same way;
  dropped on the middle of another pane, the two trade places. Drag the `+` of a
  folder row the same way for an empty new-chat pane beside the open chats: the
  bar's folder, model, effort and mode apply to it while it is
  the pane in use, and sending turns it into the chat in the same place. `Esc` or
  its cross removes it. There is one such pane at a time; a second drop moves it.
  While you drag, an empty outline of a card shows the
  place the chat will take and the open panes slide aside for it. The view
  holds up to 3 columns of 2 chats, and says so when a drop would pass that. The cross on a pane closes it. Open panes come back
  the next time Nova starts.
- **Resizing**: drag the gap beside the session list, between two panes,
  beside the right column or between its cards to resize the cards on either side. The widths of
  the session list and the right column are kept for the next start; pane
  sizes last until the split changes.
- **Message box**: it lives in the bar and writes to the pane in use. Closed,
  it is a pencil icon at the bar's right end with the microphone as a button
  beside it; the pencil shows a dot while a draft is kept. Click the pencil or
  just start typing and the bar's other items fade away while the pill widens
  into the message box, the microphone moving to its right end. More lines and
  attachments make it taller, upward. A click anywhere else, or `Esc`, closes
  it again and brings the bar back. Each pane keeps its own stats row along
  its bottom edge. Click a pane to use it; with several open, it has a
  blue outline.
- **New chat**: the prompt takes the whole main area, in the middle under
  a short greeting that changes from one new chat to the next. An empty
  new-chat pane beside open chats has its own message box and microphone in
  the pane, not in the bar. Open panes are hidden while it is up and come back
  when it closes or the chat starts. With no chat open it is always there.
- **Bar**: one outlined pill, centred in the space between the session list
  and the right column.
- **Cards**: Dashboard and Release notes open in a column on the right, beside the
  chats, one above the other when both are open. Drag the
  gap between two cards to share out the height; the open cards and their
  heights come back at the next start. A short window holds fewer cards. In a
  window too narrow for the session list, a chat and a card, the list steps
  aside and comes back when there is room; opening it closes the card. The
  column runs to the bottom of the window when the bar fits beside it, and ends
  above the bar when it does not. Settings, Library, Manage, Code and the
  other cards open over a dimmed window.
- **Reading width**: messages keep to a column 760 px wide in the middle of a
  wide pane, and the message box lines up with it. Files, diffs and the terminal use the whole pane. While a single chat has its preview open, the message box sits under the messages.

### Vault layout

**Vault** shows every note of your [long-term notes](#long-term-notes) folder as
a star in space, to fly to, search and read. Cards work as in Orbit, but the
bottom bar starts no agents: it holds settings, the filters, More and search.
Proposed notes are decided in Orbit or Console's Notes tab.

- **Stars**: grouped by folder, down to the second level. A bigger and brighter
  star is pinned or linked to by many notes; orange ones were added or edited in
  the last 3 days. A line joins two folders whose notes link to each other. A
  star keeps its place after a restart, also when notes come and go.
- **Pinned** means `pinned: true` or the tag `pinned` in a note's front matter.
- **Blink**: a star blinks for a few seconds while you or an agent read or change
  its note, and stays bright while the note is open. With reduced motion it glows
  steadily instead.
- **Names**: resting the pointer on a star shows its name. Closer in, names
  appear above the stars and never overlap; far away you see folder names.
- **Moving**: drag to turn, scroll to zoom toward the pointer, `+` and `-` to
  zoom, the arrow keys to turn. `Esc` flies back to see everything.
- **Search**: click the search icon, press `Ctrl+F` or just type, and the bottom
  bar becomes the search field. It looks in titles and inside notes, by word
  and, with the small download in Settings, by meaning. Matches light up and the
  rest dims. `Enter` flies to the best match, a note with those words in its
  name first, and `Enter` again opens it; the up and down arrows step through
  the matches. Click elsewhere to fold the field away and keep the search, or
  press `Esc` to clear it.
- **Filters**: the dropdowns Folder, Tag, Date and **All notes**, which also has
  **New** and **Important** (pinned, or five or more notes link to it). `Tab`
  goes to them from the stars or the search. **Hide folders…** in the Folder
  dropdown takes folders out of the view and is kept in `config.toml` as
  `vault_hidden`. With notes folders for several projects, the Folder dropdown
  also picks between those. The search, the filters and the picked notes folder
  are there again after a restart.
- **Reading**: click a star to open the note in the Notes tab.
- **Fresh**: notes are read again when Nova gets the focus, when you switch to
  Vault, after a save in Nova and after an agent edits one, not while another
  app writes them.

## Launch agents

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
- **Ask another model**: start a message with `@` and a model's name, such as
  `@opus` or `@astra`. Each model you name answers in its own chat beside this
  one, with the last messages of the conversation. Several models in a new
  prompt in a git repository each get their own worktree; from a chat they share
  its folder. The name must come first, so text that only mentions a model sends
  as usual, and a subagent's name wins over a model's. Settings > Behaviour >
  **Keywords for models** adds your own, such as `g = gemini-4-hydrogen xhigh`.
- In the message box, `@` picks a file, `!` runs a shell command and sends its
  output, and `#` adds a line to the folder's `CLAUDE.md`. `Ctrl+R` searches
  earlier prompts.
- Settings > New agents sets how agents start: a git worktree per session,
  the 1M context window on Sonnet, Thinking lines, Claude in Chrome, extra folders
  they can use, environment variables in `env.txt`, the most turns for one
  message, a spend cap for each agent, text added to the system prompt, Ultracode,
  other machines and Remote Control.
- Settings > Behaviour sets how chats act: pull request automation and the merge
  method, next prompt suggestions, compacting a chat early, Claude Artifacts,
  Computer use, chats that call other chats, shared memory, what every CLI
  shares, and the quality rules below.
- **Give agents these quality rules** (Settings > Behaviour, off by default) tells every new and
  resumed chat, on any provider, to hold to basic quality rules while it builds
  or changes an app or page, without being asked. There are four groups:
  spacing and text, states, reliability and performance. Each has its own
  switch. **Edit** opens a group's rules in your editor (they are kept in
  `standards/` in Nova's settings folder), and **Reset** goes back to Nova's
  own. **Idle CPU target** and **Memory target** are the numbers agents aim for,
  decimals such as 0.3 included, and 1,500 MB is fifteen hundred; 0 means they only measure. A project's own written standards win. In Eco and
  Feather mode the checks at the end of each group are left out. The rules cost
  time: small test apps took over twice as long and used about half again as
  many tokens. In Eco mode the difference was small.
- **Give a coordinator's threads Eco mode and these rules** (Settings > Behaviour, on by
  default) starts a coordinator's threads in Eco mode with the quality rules,
  even while the switch above is off: in tests that cost less than a plain
  chat and left fewer faults. A mode on the bar, a workflow rule's mode or one
  the coordinator picks wins, and other chats are not changed. The coordinator
  also gives a thread a specialization that fits, and has another thread check
  changes you can see or that run in the background. A coordinator that is
  already running follows a change here once it restarts.
- **Give agents your design system** (Settings > Behaviour, off by default) tells every new and
  resumed chat, on any provider, which fonts, type scale, colours, spacing,
  corners, component library, icons, motion and themes you like, plus free
  notes. Agents use it only when they design or change an interface. What you
  ask for and the project's own rules win. Every field is optional and only
  filled ones are sent. Write colours as `#FF7A1A`, `rgb()` or `hsl()`, or pick
  one with the dot; anything else is kept but not sent. Each project can have
  its own values in its Design tab (see [Projects](#projects)).
- **Compact at 40% of a 1M context** (Settings > Behaviour) shows what will
  really happen: until you click it, it follows Claude Code's own auto-compact
  window (its `settings.json`, the folder's, or its environment variables), and
  the row says where that comes from, such as "Set in Claude Code: 400K". On
  compacts at 400K tokens; off lets Claude chats fill the whole window. Either
  way Nova passes the choice as it starts the chat and never edits Claude
  Code's files.
  Other providers compact at the same share of their own window: Codex, Grok
  and Antigravity are told at launch, and opencode, Copilot and Kiro get a
  compact command after a turn that went past it. While Nova only follows
  Claude Code, a limit you set yourself in Codex's or Grok's `config.toml`, or
  in Grok's or Antigravity's environment variable, wins. Gemini and Qwen get a default that your own setting always beats. Off
  leaves every other provider to its own limit.
- The mode button on the bar starts new agents in fast, persistent, eco,
  feather or ultracode mode. It shows the icon of the mode that is on, or of the last one you
  used, or a bolt before you use any. With a chat Nova has run in
  focus, it shows that chat's mode instead, also after a restart. One mode is on at a time, and a chat
  keeps the mode it started with until you click that mode's lit icon in the menu, which turns it
  off for the chat and for new agents. The chat's session restarts for that once it is idle. [When to use each mode](modes.md) has advice and results.
  - **Fast mode** is the provider's own: quicker answers at a higher price, on
    Claude and Codex models that have it.
  - **Persistent mode** lets a Codex chat keep working on one task for up to 24
    hours, on models whose Codex catalog offers it.
  - **Eco mode** spends about a third less for the same quality, on every model
    of every provider: smaller reads, fewer steps and shorter replies. Your
    effort setting stays ([results](modes/eco.md), [rule by rule](modes/eco-rules.md)).
  - **Feather mode** spends less than half: Eco with a lower quality target, at
    low effort. Best for clear tasks; plans, audits and hard problems can miss more
    ([results](modes/feather.md)).
  - **Ultracode** is for very large or complex tasks, such as audits,
    migrations across many files, big refactors, research and reviews. The
    work is split across many agents working in parallel, and their results are
    checked before they are combined, so it uses far more tokens and time.
    Picking it shows a one-line warning. Each run is planned, fanned out (one
    agent per part), verified (separate agents check each result) and merged by
    the chat. On Claude models Claude Code's own ultracode (its dynamic
    workflows) does the work; Nova turns it on for the session, so every
    message in the chat uses it. On other providers Nova runs it: the chat gets
    Nova's chat tools and shared memory, whatever those switches say, and
    instructions to start one chat per part titled `Fan out: <part>`, check each
    with a chat titled `Verify: <part>`, and merge. Those chats branch off the
    chat's strand in their model's colour, and the chat's **Workflow** view (in
    **⋯**) lists the four phases with each worker's state and how many are
    done. Claude's own workflow runs show there too. While an ultracode chat
    works, two violet lights run round its card. With that chat's card open, the
    Ultracode icon in the mode menu turns ultracode off for that chat. Settings >
    New agents > **Run size** (default 10, `run_size` in `config.toml`) is the most
    agents one run uses at once, and **Auto ultracode** (off by default,
    `auto_ultracode`) starts a new chat in ultracode when its task looks large,
    with a notice.
- The **specialization** button, right of the mode button, gives a chat one job
  on top of any mode. With a chat open it sets that chat, at any point, from your
  next message on; with no chat open it sets the next new chat only. One is on
  at a time, and a click on the lit icon turns it off. It works on every
  provider and comes back after a restart, a fork and a handoff.
  - **UI review**: holds what it builds to all four groups of build standards and
    checks it before it is done. Asked to check, it goes through every view,
    state and window size in the running app and reports what is off, with
    numbers.
  - **Bug hunt**: goes through the code function by function, asks what a user
    can do to break each one, and reports each bug with the steps that show it.
    It fixes nothing unless you ask.
  - **Performance**: times every operation first, then removes each cost it
    finds, not only the biggest, with results, look and feel unchanged.
  - **Review** and **Security review**: go through the changes, or the code you
    name, and list every real problem, most important first. `Alt+Shift+R` and
    `Alt+Shift+S` still send one review at once.
  - **Ideas only**: reads the project's notes, numbers and code, and lists
    options with costs, risks and a first pick. It changes nothing.
  - **Ship**: finishes the work and does all of the project's own release
    preparation, also when you only say "wrap it up". It releases only when you
    ask.
  - Bug hunt, Review and Security review split large code into parts and start
    one subagent per part. They find far more and use more tokens:
    [what each specialization was measured to do](specializations/README.md).
  - **Make coordinator** (**New coordinator** with no chat open) is a shortcut,
    not a specialization. It is dimmed, with the reason, when it cannot run.

  Nova adds the text to the end of your next message and does not show it in the
  chat; other apps that open the session do show it. A message that starts with
  `/` goes out unchanged, and the text waits for the one after it. After a
  compaction it is sent again. UI review, Bug hunt and Performance use the rules
  from the quality rules in Settings > Behaviour, with your edits, even when that switch is off.
- A chat's header shows its mode and specialization as icons left of the title.
- **Import sessions**, a tab of the **Code** card, lists older Claude, Codex
  and Kiro sessions, newest first; pick one to read or continue it in Nova.
- Settings > Accounts keeps Claude logins, API keys (stored in Windows
  Credential Manager) and Bedrock and Vertex profiles. New agents use the
  account you pick. A sign-in button shows on the bar when you are signed out.
  Each login shows its plan in a box at the right end of its row: Claude, Codex
  and Kiro name theirs, and the others say whether they are signed in or use an
  API key. **Change Claude plan** opens the plan and billing page in your browser.
- **Several logins of one provider**: under the provider's name in Settings >
  Accounts, **Add a Codex login…** adds another Codex subscription, and the same
  works for opencode, Copilot, Gemini, Qwen and Grok. Give it a name and sign in
  in the console window that opens. Click a login to use it for new chats, click
  its chip to sign in again, and × twice, not as a double click, to remove it. Its
  folder with the sign-in stays, and a new login never takes over an old folder,
  even with the same name. Kiro and Antigravity keep one login for the whole computer, so they are listed under
  **One login only**.
  - Each login has its own folder in `%APPDATA%\nova\accounts`. When a chat
    starts there, Nova copies the CLI's settings and instruction files, such as
    Codex's `config.toml` and `AGENTS.md`, if yours are newer. Skills, commands
    and similar folders are linked, so they are always the same. Sign-ins are
    never copied. opencode keeps its settings outside the login folder, so all
    its logins share them.
  - A chat stays on its login, also after a restart. **Hand off** lists the other
    logins under **Same model, another login**. If you remove a login, its chats
    carry on in a new chat on the login you use now. If the file of the login that
    new chats use is gone, Nova goes back to the main login and says so once.
  - The usage rings, their details and the usage alerts are kept for each login.
    The bar shows the open chat's login, or the one new chats use, and names it
    when you have more than one. The model list follows the same login: models
    that only another login has are greyed out.
- Settings > Providers turns on Codex, opencode, Kiro, GitHub Copilot, Gemini,
  Qwen, Antigravity (Google's `agy` CLI, with its effort levels as separate
  models) and Grok (xAI's `grok` CLI). Each runs through its own CLI and
  sign-in, and its models join the model list, where you can rename and
  reorder them and switch each one on or off. A model its provider stops
  listing leaves the list. Hold `Shift` on a move button to send a model to the top or the bottom.
  A provider whose CLI is missing has a Download button, and Settings >
  Accounts has the logins of each provider CLI that is installed.
- **Local models** run on your own computer through Claude Code, with no Claude
  account and no cost. With Ollama running at its usual address, each model
  it has is in the model list as `name (Ollama)`; there is nothing to set up.
  Settings > Providers > **Local models** shows whether each server runs and
  how many models it has, and takes others: click **Add a server by its
  address…** and type an http or https address, with a name before it if you
  like. The server must speak the Anthropic Messages API. The ports most use:

  | Server | Address | Note |
  |---|---|---|
  | Ollama | `http://localhost:11434` | Built in |
  | LM Studio | `http://localhost:1234` | 0.4.1 or newer |
  | llama.cpp server | `http://localhost:9931` | Or the port you started it on |
  | vLLM | `http://localhost:8000` | Start it with `--enable-auto-tool-choice`, `--tool-call-parser` and a `--served-model-name` without a slash |
  | LiteLLM proxy | `http://localhost:4000` | |

  Click an added server to set the key it asks for (kept in Windows Credential
  Manager, the macOS Keychain or the Linux keyring) and × to remove it with
  its models and key. The list is read again when you open Settings or the
  model picker; a server that is off leaves the picker until it runs.
  - Claude Code needs a large context: give the model 64K tokens or more. In
    Ollama that is the context length in its settings, or
    `OLLAMA_CONTEXT_LENGTH=64000`. Nova uses the size the server reports, else
    64K, and refuses a model that reports less than 16K.
  - The whole chat uses the picked model, subagents included. Changing the
    model restarts the chat's session once it is idle, and a chat stays on its server.
  - A chat that would start in Auto starts in Manual, because Auto would make
    the local model judge its own actions. You can still switch in the chat.
  - Remote control and usage limits do not apply, and Usage history counts
    these chats under Local models. Chats in SSH and WSL folders cannot use them.
- **Images and video.** The model list ends with an **Images and video** group:
  pick one, describe a picture or a short clip, and it shows in the chat. The
  next message changes the last picture ("make it darker"), and a picture you
  attach is the starting point. Files are kept in `%LOCALAPPDATA%/nova/made`.
  - With your plans, through the provider's own CLI and with no API key:

    | Provider | Pictures | Video |
    |---|---|---|
    | Codex | Yes, not on ChatGPT Free | No |
    | Grok | Yes, needs a Grok subscription or credits | Yes, the same |
    | Antigravity | Yes | No |

    A provider must be on in Settings > Providers. One that ran out says **no
    credits left** beside its name for a day, or until it works again. The other
    providers have no image or video tool.
  - With your own computer, from a server you add in Settings > Providers >
    **Local models**:
    - **ComfyUI** (`localhost:8188`): each checkpoint makes pictures as it is. For
      other models and for video, export a workflow with **Export (API)** and put
      the file in ComfyUI's `user/default/workflows` folder. Your words replace
      `{prompt}` in it, or else the text that leads to the sampler. A workflow
      saved the normal way is not listed. A workflow with a Load Image node gets
      your picture.
    - **Any server with `/v1/images/generations`**, such as LocalAI: models with
      a known image model's name (flux, sdxl, stable-diffusion, image and so on)
      are listed here instead of among the chat models. Pictures only, and a
      follow-up message makes a new picture unless you attach one.
  - Agents can do it too: chats in Nova get the tools `make_image` and
    `make_video` when something you have can make one, so Claude can ask for a
    picture in the middle of a task. They ask first in the chat's permission
    mode, because they use your plan's quota.
  - Pictures a Codex chat makes by itself show in that chat as well.
- Settings > Behaviour > Chats can call other chats (off by default) lets the
  agent in a new chat call a chat on any other account, provider or model:
  a Claude chat on your subscription can ask an API-key account, Codex or
  Kiro, and back. Nova gives the agent five tools: `list_targets`,
  `start_chat`, `send_message`, `read_reply` and `resolve_chat`. A called chat gets
  `thread_result` for its [result](#coordinator-and-threads). It
  is a normal chat titled `From <caller>: <prompt>` or with a title the caller
  gives it, and its permission requests show in Nova as usual. It runs in the
  caller's folder or one from the bar's folder list, in its own git worktree if
  the caller asks, never with a freer permission mode than its caller or your
  default, and cannot call further. The caller, such as a project's coordinator,
  can pick its mode (fast, persistent, eco, feather or none); otherwise it starts
  in the workflow rule's mode, or the bar's. It can also give it a specialization
  (all but Ship), at the start or with a later message. One chat may have 20 open at once. Nova
  messages the caller when a called chat finishes, fails or has waited a minute
  for you; messages that come while the caller is busy are sent together. Chats
  already running keep what they started with.
- **Workflows**, a tab of the **Code** card, holds rules that pick the provider,
  model, effort and mode a chat starts with. A rule fires on a Nova action (New chat,
  Review, Security review, Fix CI, Address review comments, Handoff, Scheduled
  prompt), on a prompt prefix such as `/design`, or on keywords in the prompt.
  The first match wins: the action's rule, then prefixes, then keywords.
  **Start from** adds an example rule for coding, review, design or security.
  The prompt bar shows the rule it will use as a chip, and `Alt+W` uses the
  bar's model for that chat. A Handoff rule only picks the model the handoff
  picker starts on. Rules live in `config.toml` as `[[workflows]]`.
- Settings > Behaviour > **Shared memory for a chat and its subagents** (off
  by default) gives a new chat and the agents it starts one memory for the
  task: its goal, decisions, facts, failed attempts, tests and blockers, kept
  as markdown files in `.nova/context/<task>` in the chat's folder. In a Nova
  project the files are in the project's folder, also for a chat in a worktree,
  and all its chats share facts, failed attempts and blockers in
  `.nova/context/project`; goals, decisions and tests stay with the task. When
  a chat from before v0.6.13 opens again, its facts, failed attempts and
  blockers are copied there, and the old files are kept as `.md.moved`. The agents
  get four tools to search, read, add to and retire entries. A chat is shown
  only the entries that fit its work: its files, its issue numbers and the
  words of your last messages, and always your own entries, blockers, failed
  attempts and the live goal. One line says how many more there are to search.
  Claude chats and their subagents hear new entries after their next tool call,
  other providers' chats with your next message; you do not see that text in
  the chat. One message brings at most 3,000 characters.
  - An entry can name its commit, file or test, and is marked when it came from
    a web page or other outside text, so agents check it first.
  - When an agent adds an entry on the subject of an older one, Nova shows it
    the older one, and the agent confirms whether it is replaced.
  - Test results and release progress are struck once their version ships (the
    newest version tag, or the version in `Cargo.toml` or `package.json`). Those
    that say something was not checked stay, and the coordinator is asked to
    save them as known gaps first.
  - No agent can retire your own entries.
  - A chat that has used 75% of its context is asked once to record what is
    missing before it compacts.
  - The Context tab shows how often the entries were shown to agents and found
    or read by them, in total and after each entry.

  A new goal strikes the agents' goals that are more
  than 10 minutes older, with the reason; they stay in the file, and your own
  goals are never struck. The agent is then asked to strike what only the last
  task needed, and to put what later sessions need in your long-term notes. Once the chat has
  started a subagent it shows a **Context** tab (`Ctrl+7`), where you read and
  edit the files; lines you change are marked as yours. Nova adds `.nova/` to
  the repository's `.git/info/exclude`, so the files stay out of git.
- When a chat stops on a usage limit or the spend cap, its error row offers
  **Continue on** chips for up to two other providers or accounts that still
  have usage. A click starts a fresh chat there with the conversation so far
  and tells it to carry on. Settings > Providers > **Continue on another
  provider when one runs out** (off by default) does that by itself, in the
  order of the list under the switch. In a narrow chat the row's buttons wrap onto more lines.
- Settings > Providers > **Continue on another login when one runs out** (off by
  default) moves a chat that stopped on a usage limit to the next login of the
  same provider that is signed in and has usage left, Claude included, and keeps
  its model. It starts a new chat with the conversation so far, and a line in
  both chats names the login. When no login has usage left, Nova says so once
  and the chat waits for its reset. By itself, Nova never moves a chat from a
  subscription to an API key, Bedrock or Vertex, or to a login it does not know
  to be signed in, with this switch or the one for other providers. A Claude
  login whose files do not name a subscription is left out too; the
  **Continue on** chips still offer those. A chat you stop or move yourself is
  not moved again for the same limit. Codex says
  exactly when a limit is reached; for the other CLIs Nova reads it from the
  error message, and assumes an hour when no reset time is given.
- Settings > Behaviour > **Continue a chat when its usage limit resets** (off
  by default) tells a chat that stopped on a usage limit to carry on about a
  minute after the limit resets, if it is still open in this run of Nova and
  has not continued somewhere else.

> [!NOTE]
> Effort, `/context`, rewind and Remote control work with Claude only, usage
> rings with Claude, Codex and Kiro. Grok chats have no plan mode, because its
> CLI offers no modes to other apps.

- **After a restart** another provider's chats are listed again with their
  title, folder, model, time and whole history (the newest 300), also when Nova
  was killed in the middle of a turn. Send a message to carry on: the provider
  opens the chat again if it can, otherwise a new chat starts from a short
  handoff. Rename and Delete work on them too; a deleted chat goes to the
  Recycle Bin.

## Inspect and talk

- Hover a strand for its card: model, effort, folder, status, context, tokens,
  duration, files changed with lines added and removed, and the latest message.
  It works while a card is open too, except for the strand of an open chat.
- Hover information (tooltips, the changed files list) shows for whatever is
  under the pointer; its card does not need the focus.
- Hold `Space` on a hovered or selected strand to peek at its chat. The wheel
  scrolls it, and letting go closes it. The key can be changed in Settings >
  Hotkeys.
- Permission requests appear on the card with Allow and Deny, with the command
  or path on its own line. Always allow also saves the rule Claude suggests,
  so the same kind of request is not asked again.
- An MCP server that asks for input gets a form card in the chat, or a link to
  open, each with Decline.
- Click a strand to send that agent a message. Files, Diff, Terminal
  and Context open from the chat's ⋯ menu, and the arrow beside the view's name
  goes back to the messages; in the Console layout they are tabs. Tool calls show under the message they
  followed: the last three, with the earlier ones behind a click. Click a cut
  call to see all of it, such as every line of a command and the call's other
  inputs, up to 8,000 characters: a tool name too long for its column ends in `…` and
  is shown whole above the call's text. A setting gives them their own tab
  instead. File changes get rows of the same kind with their added and removed
  lines: click one to open the file at the changed line, and close the file to
  go back to the messages.
- Rest the cursor on the `+x −y` or the file count in a chat's bottom line for
  the changed files and how much each changed. Click one to open it at its
  latest change.
- A message of yours longer than 11 lines shows its first 8 lines with **Show
  more** under them; a click shows all of it, **Show less** folds it again, and a
  search match inside opens it.
- What Nova, a subagent, another chat or a background task wrote into a chat is a
  row like a tool call: a name (Nova, Subagent, Chat or Task), then the text, on
  the same connecting line as the calls around it. It follows their fold, and
  opens on a click when there is more to read.
- What happened between two messages (thinking, tool calls, file changes,
  hook notes, pictures and documents) has one line above it that counts it,
  with a caret. Click the line to hide or show all of it. A hook's note, such
  as "Hook changed `Bash`", folds with the calls around it instead of ending
  the line's reach. Everything starts open, and a compaction line always stays
  visible.
- A file change row names the file, not its path; rest the cursor on it for
  the path.
- While a chat works, the last line of Messages has the thinking orb and says
  what is happening and for how long: starting Claude, sending your prompt,
  running your hooks, waiting for the model, thinking (with its token count),
  writing, or running a tool. Other providers' chats and sessions Nova only
  watches say "Working".
- What you sent sits on a faint grey tint. It is dimmed until the model has it,
  then takes its usual colour. One sent while the agent is busy stays dim until the agent picks it
  up, which is after its current tool call.
- Scroll up to read back to a chat's first message; older messages load as you
  get near them. What you are reading stays in place while the agent writes; at the
  end of the chat, the newest message stays in view.
- A reply appears as Claude writes it. Rest the cursor on a message to see how
  long ago it was sent, and to copy it. A tool call shows how long
  ago it ran.
- The mic button in the message box, or `Alt+V`, dictates: a Whisper speech
  model on this PC turns what you say into text at the caret. Words type out,
  underlined, while you speak, and settle into plain text each time you pause.
  It is given the file names and identifiers from the chat's last
  messages, so it spells them the way the chat does. The first use downloads
  the model (148 MB, English) to `%APPDATA%\nova` and shows the progress. The
  button, `Alt+V` or `Esc` stops it, and so does leaving the window; the words
  still being heard are kept.
- `Alt+Shift+V` starts voice chat with the open chat: Nova sends what you say
  when you pause, reads the reply aloud without its code blocks, then listens
  again. Speak while it reads to cut it off: what you say is your next message.
  Speak while the agent works to add something; it gets that after its current
  step. Say "stop" to stop it. Nova takes its own voice out of what the microphone
  hears, so it does not answer itself. Settings > **Voice** sets the microphone, the pause and
  the voice that reads.
  `Esc`, `Alt+Shift+V` or `Alt+V` ends it.
- `/cloud PROMPT`, the **Cloud session** tab of the **Code** card or `Alt+K` sends a
  prompt to a new cloud session on claude.ai/code. It shows in the session
  list with a cloud icon and its link. **Teleport** in its ⋯ menu, or `Alt+T`,
  brings it into a local chat. With Codex, Kiro or Copilot on under **Providers**,
  the card has a menu for whose cloud runs it, and `/cloud kiro: PROMPT` (or
  `codex:`, `copilot:`) picks it in a message. Kiro and Codex answer in the
  session's chat when they are done. Kiro works on what is pushed to the folder's
  GitHub repository, and its tools run without asking. Copilot opens a pull
  request. Only Claude's sessions can be teleported, and the others take no
  more messages from Nova. Nova lists only the cloud sessions it started,
  until it restarts.
- `Enter` on a working agent holds the message in Nova until the turn ends:
  a row above the message box shows it with **Edit**, which puts it back in
  the box to change (no rewind), and **Send now**. `Ctrl+Enter` sends it to the
  agent at once, which reads it at its next step; until then it is dimmed and
  has no Rewind or Edit and resend. `Ctrl+.` stops the turn. `Esc` never stops an
  agent: it only closes the chat or the message box.
- Plans and questions appear as cards in the chat: approve a plan or keep
  planning with feedback, and answer questions with options or your own text.
- To-do lists and tasks show as a live checklist. Thinking folds to one line;
  click it to read it.
- **Rewind**: hover a message you sent to fork the chat from before it, with
  or without restoring the files changed since. **Undo this turn's file
  changes** in the same menu puts back only the files that turn changed and
  leaves the chat as it is: it lists the files, a second click confirms, a
  file the turn created goes to the Recycle Bin, and **Redo this turn's file
  changes** brings them back while Nova stays open. All of it works in a chat
  on an SSH or WSL machine too, where a created file goes to that machine's
  trash.
- **Second opinion**: a row in the ⋯ menu of a chat that changed files. Another
  model reads the changes in its own chat under this one, asks before it runs
  anything, and its answer comes back into this chat. Settings > Behaviour picks
  the model (a model of another provider when empty) and has a switch, off by
  default, that asks after each turn that changed files. Chats with a goal,
  coordinators and chats that other chats started are left out of the switch.
- **Save a replay**: a row in the ⋯ menu of a Claude chat. Nova draws the session
  in Orbit as a 15 second video with the waiting cut out, and saves it in
  Downloads as MP4, or as GIF on macOS and Linux.
- **Pinned messages**: the pin that shows when you rest on a message keeps it as a
  line at the top of the chat. The newest three show; a click goes to the
  message, and the cross unpins it. Pins stay after a restart and a handoff.
- **Handoff**: the row in a chat's ⋯ menu, or `Alt+G`, opens a list of every
  signed-in provider and model with the chat's own model picked, so `Enter`
  keeps it. Nova then asks the chat for a summary and starts a fresh chat from
  it on that model, in the same folder with the same effort and mode. A chat
  that worked in a git worktree carries on in that worktree, and the new chat
  stays in the same folder group. Use it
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
  rewound, and after Nova restarts. A chat on an SSH or WSL machine takes
  folders of that machine only: type the path, and Nova checks there that the
  folder exists.
- **Diff tab**: every edit as a unified or side-by-side diff, added lines in green
  and removed ones in rose, with coloured
  syntax, for the session, the working tree, a branch or a commit. A pending edit opens there with
  Accept and Reject on each hunk, and Allow sends only the accepted ones.
  Click a line to comment on it, then send the comments to the agent.
- A chat's Files, Diff, changed files list and line counts include what its
  subagents changed, and for a project's coordinator what its threads changed.
  A fork icon marks those files; rest the pointer on one to see who changed
  it. The Diff tab loads the edits of up to six finished threads at a time.
- **Files tab**: click a file to open it beside the list, in syntax colours
  with line numbers. Click in the text to edit it (selection and clipboard
  work; the message box gets the keyboard back with `Esc` or a click outside),
  and `Ctrl+S` saves with the file's own line endings. Buttons above the text
  save, open the file in its default app, show it in File Explorer, and close
  it. An unchanged file follows the agent's edits on its own; with unsaved
  edits, Save asks whether to overwrite the newer file or reload it. Edits to a
  file you close stay until the chat closes. Files over 1 MB and binary files
  only get the open buttons.
- **Terminal tab**: a PowerShell in the agent's folder, with a coloured prompt,
  coloured commands as you type them, and the colours your programs print. A
  command moved here from a message covers the shell until it ends; `Enter`
  then goes back to the shell.
- **Preview** (`Ctrl+6` or the globe in the chat's header, Windows): a live
  browser beside the chat's messages, the Edge WebView2 that ships with
  Windows. Drag the divider to share the width; Nova remembers it for every
  chat. An Orbit card grows to fit both, and a card too narrow for both shows
  the page alone until you close it or pick another view. Files, Diff and
  Terminal can stay open beside the page. The same key, the globe or the
  cross closes it. The first page an agent opens shows the preview by itself
  when the card has room for both. It opens the chat's dev server by
  itself the first time, taking the newest `localhost` address the Terminal
  tab, a command run in the messages, a background task or a tool call printed, and you can type any
  address. Back, reload and open-in-browser sit beside the address. Each
  chat has its own tabs, up to 8, in the row above: a link that opens a new
  window becomes a tab, and so does a sign-in popup, which closes itself
  again. A tab you leave is paused, and only the last three stay in memory:
  an older one loads again when you return, without its back history or text
  you had typed. After 15 minutes out of sight any tab, the agent's too, leaves
  memory the same way, unless you typed in it. Sign-ins last over a restart of
  Nova.
  The agent works in a tab of its own, marked with a dot and "Agent". It never
  switches your tab or takes your cursor, and a ring on the page shows what it
  clicks or fills. It gets
  six tools for it, so it can check its own work: `preview_navigate`
  opens or reloads a page and waits for it to load, `preview_screenshot`
  returns a picture of the page, and `preview_console` returns the page's
  console messages, failed requests and uncaught exceptions since the last
  read. `preview_read` returns the page's text and its links, buttons and
  fields, each with a short ref; `preview_click` clicks one of them like a
  mouse would, and `preview_fill` sets a text field, select, checkbox, radio
  button or editable text and can submit the form. Password values are never
  returned, and frames from other sites are out of reach. The tools reach only
  the agent's own tab, never your tabs or Nova itself. The eye button shares
  the tab you look at: the agent can then read it, not click or type in it,
  until you press the button again or close the tab. They ask like any other
  tool, and deny rules hold for them: `mcp__nova__preview_click`, or a `Read`
  rule for a file on this PC opened in the preview.
  The page hides while a menu, tooltip or another card is over it.
- **Mark up a page** (`Alt+A` or the comment icon in the preview's bar,
  Windows): point at any part of the page, click it, and write what should
  change. While it is on, links, buttons and forms do nothing. `Enter` adds
  the note, `Shift+Enter` makes a new line, `Esc` closes the note box and then
  leaves the mode. Each note is a numbered pin on the page and a chip with the
  same number in that chat's message box, so you can add words and send them
  together. Click a pin to change or remove its note. The agent gets each note
  with the page's address, a CSS selector that finds that one element, its
  text, HTML, size and main styles, a picture of it, and the component or
  source file when a React, Vue or Svelte dev build tells it. The picture is
  left out when a filled-in field, a frame from another site or an embedded
  file could be in it, or when Nova cannot tell. Pins go when the page loads
  anew; the chips stay until you send or remove them, and a note you were still
  typing becomes a chip. Until you leave the mode, agents cannot click, fill in
  or open another page in that tab. In a frame from another site you can only
  mark the frame itself, and SVG and XML files cannot be marked up. A page that
  keeps covering the notes ends the mode, and the icon's tooltip says so.
- **Websites in the preview**: Nova itself asks before an agent uses a page
  that is not a local address or a file, whatever the chat's permission mode.
  Reading a site asks the first time in a chat. **Always allow** saves the
  rule `Preview(example.com)`, which **Permission rules** shows and removes,
  and a deny rule there closes a site to agents. Every click and every typed
  text asks each time and cannot be always allowed, because Nova cannot tell
  a like or a post from a harmless click. Only a plain link to the same site
  and a button that just unfolds something go ahead. No answer within about
  2 minutes is a no. claude.ai never opens in the preview.
- **Drafts**: a comment, reply or post an agent writes for you shows as a
  card in the messages (the `preview_draft` tool, which any agent Nova starts
  may use without asking). Click the text to edit it, `Esc` ends the edit.
  **Copy** copies it, and **Insert** (Windows) puts it at the cursor of the
  text box you last clicked in your own preview tab, rich editors like Quill
  and Draft.js too. It never presses Enter or a button, so nothing is posted
  until you do it. The card says so when no box was clicked. Boxes inside a
  frame from another site are out of reach: use Copy there. An edit is kept
  until Nova quits.
- **File cards**: a Word document, spreadsheet, slide deck, PDF or web page
  the agent makes shows as a card under the message that made it and at the
  top of the Files tab, with its type and size. A click on the card, or
  **Preview**, opens it in the
  preview beside the messages: PDFs and web pages as they are, and Office files as a plain
  page of their text, tables and slides (no scripts run, the first 2,000 rows
  of a sheet). **Open** starts the app Windows uses for that file and **Show
  in folder** selects it in Explorer. A web page in the Files list has a
  Source / Rendered choice. A page or Claude Doc a chat publishes to claude.ai
  gets a card too; it opens in your browser, where you are signed in. The
  card's tooltip says where a click opens it: an Office file over 200 MB, and
  every file on macOS and Linux, opens in its own app.
- A chat's ⋯ menu has git (branch, pull request and CI status; commit, new
  branch, open a PR; send failing CI to the agent), the terminal, Claude
  settings and transcript export to Markdown in Downloads.
- **Pull request automation** in a chat's ⋯ menu, for chats Nova runs in a git
  folder, each switch starting from its default under Settings > Behaviour:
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
    While a coordinator still has open threads or checks for that branch,
    auto-merge waits for its OK on that very commit, and the chat says what it
    waits for. The coordinator gives the OK with the `allow_merge` tool, or
    resolves the threads. After a restart it has to give the OK again.
  - **Auto-send review comments**: new unresolved review threads and review
    summaries are sent to the agent as one prompt, quoted as reviewer comments
    with file, line and author. Comments already sent are remembered across
    restarts. **Address review comments** pulls them in now.
  - **Review** (`Alt+Shift+R`) sends `/review` and **Security review**
    (`Alt+Shift+S`) sends `/security-review` to the chat. Both are in `Ctrl+K`
    and on a right click of the chat's row, not in the ⋯ menu.
  These need the GitHub CLI (`gh`) signed in.
- **Remote control** in a chat's ⋯ menu lets you continue the chat from the
  Claude app or claude.ai/code. The link is copied when it turns on. `Alt+R`
  turns it on or off for the open chat.
  **Remote control on by default** in Settings > New agents turns it on by
  itself for every Claude chat Nova starts or resumes, in **All folders**,
  **Only these** or **All except these**; a folder on the list counts with its
  subfolders and git worktrees. The chat's own switch wins for that chat, also
  after its process restarts. The link is not copied then, and an account
  without Remote Control gets one short note, not an error in each chat.
- **Dispatch from phone** in Settings > New agents, or `Alt+D`, starts new agents
  from your phone: it keeps Claude Remote Control running in the bar's folder,
  so an agent you start there from the Claude app or claude.ai/code shows up
  in Nova as a strand. The row shows whether it is off, starting, on or failed
  and why, with its folder, and its tooltip has the
  claude.ai link, which is also copied when it first connects. It comes back
  after a restart and starts again by itself if it stops. **Dispatch into**
  below it chooses This folder or All projects: then every project and recent
  folder on this computer, up to 8, can be picked in the Claude app. Each one
  keeps a hidden Claude running, about 150 MB of memory. A folder Claude Code
  does not trust yet has to be opened once in a terminal with `claude`.
- **Claude in Chrome** lets an agent use Chrome or Edge through the
  [Claude in Chrome extension](https://code.claude.com/docs/en/chrome) (a
  claude.ai sign-in is needed). Turn it on for new agents under Settings > New
  agents, or for one chat in its ⋯ menu; `Alt+B` does the same for the open
  chat, or for new agents when no chat is open. The CLI cannot switch it on a
  running session, so the chat's session restarts once it is idle and carries
  on with its messages, and a line in the chat says so. When an agent asks to
  act on a website, the card shows the site with Allow once, Always allow this
  site (saved as `ClaudeInChromeDomain(site)` in the folder's
  `.claude/settings.local.json`) and Deny. When a browser tool answers that no
  browser is connected, the chat says so once, with what to check, and its ⋯
  menu shows "on, not connected" and **Connect Chrome**, which opens
  `claude.ai/chrome` in Chrome. The extension must be on in the Chrome profile
  you have open, and signed in to the same claude.ai account and organization as
  Claude Code. **Open Chrome when a chat needs it** in Settings > New agents, off
  by default, does that step for you: Nova opens `claude.ai/chrome` in Chrome when
  a chat calls a browser tool while no browser runs (Windows), and when the tool
  answers that no browser is connected. Calls and chats that need it within the
  same minute open it once, and a chat that is told again that no browser is
  connected does not open another tab.
- **Chrome view**: when an agent uses Claude in Chrome, the area beside the
  messages gets a **Preview / Chrome** switch. The Chrome side shows the site,
  what the agent is doing (Clicking, Typing, Reading the page), a Stop button
  and the newest picture the browser tools sent back; there is no picture until
  the agent takes a screenshot. Subagents count for their chat. It opens by
  itself the first time a chat uses Chrome, when the card has room for both and
  no preview is open. Closed, it stays closed for that chat until `Ctrl+6` or
  the globe opens it. It is view only: a click on the picture brings your
  Chrome (or Edge) window to the front on Windows and macOS.
- **iOS Simulator** (macOS with Xcode only; checked by a test on GitHub's Mac,
  never by hand): the area beside the messages gets a **Simulator** side with
  the live screen of Apple's virtual iPhone or iPad. Click its name to choose
  another one, **Start** and **Stop** turn it on and off, and **Home** goes
  to the home screen. A click on the picture is a tap and a drag is a swipe.
  Open it with `Ctrl+6` or the globe. Nova takes about two pictures a second,
  only while the view is on screen. Taps need
  [AXe](https://github.com/cameroncooke/AXe), a free tool, because Apple's own
  command line cannot tap: `brew install cameroncooke/axe/axe`. The view shows
  that line while AXe is missing, and what to do when Xcode is.
  Agents get eight tools: `simulator_list`, `simulator_boot`,
  `simulator_install` (the `.app` folder the agent built with `xcodebuild`),
  `simulator_launch`, `simulator_screenshot`, `simulator_tap`,
  `simulator_swipe` and `simulator_type`. Those that act answer with a new
  picture. They ask like any other tool, and rules hold for them, such as
  `mcp__nova__simulator_*`, or a `Read` rule for the app to install. The view
  opens by itself the first time an agent uses a simulator, when the card has
  room for both. A turned or folded screen can be seen but may refuse taps.
- **Interactive pages from MCP servers** (MCP Apps, Windows, Claude chats): a
  tool that comes with a page (a form, a chart, a map) shows it in the
  messages, under the tool call, once the tool has finished. The page follows
  Nova's light or dark look and asks for its own height, up to 600 px. It runs
  in a sandbox: it reaches only the sites its server declares, and none of your
  files, sign-ins or the rest of Nova. It can call only tools of the same
  server that allow pages, and each call goes through the chat's permission
  mode and rules; a card that comes from a page says so. If one of your
  `PreToolUse` hooks fails, the page's call is not run. A link you click in it
  opens the way links in a chat do, and a message it suggests lands in the
  message box unsent. Folding the messages, a menu or a card over the page hides
  it. Pages far off screen are closed and load again when you scroll back, so
  what you typed in one can be lost. A chat reopened after a restart shows the
  tool's text, as macOS and Linux do.
- **Control your computer by voice** (Windows, while **Computer use** is on).
  Hold `Ctrl+Alt+V` in any app, say what you want ("open the calculator", "reply
  to Ana that I am late") and let go. Claude Haiku looks at your main screen and
  does it with the mouse and the keyboard. A small bar at the bottom of the
  screen shows what it heard and does. Common commands, such as "scroll
  down", "copy" or "open Notepad", run at once without a model.
  - Before it sends, posts, deletes, buys, installs or runs something, it asks:
    hold the keys again and say yes. Anything else stops it. It never types in a
    password field, and your Computer permission rules that deny hold here too.
    It knows a button by its name, so a button that hides what it does is not
    caught: watch it when it matters.
  - Press `Esc` twice or move the mouse to stop it.
  - Teach it your words: "when I say ship it, I mean press control enter". "Forget
    ship it" takes that back, "forget everything" all of it. A short request that
    led to the same key twice in an app runs at once the next time.
  - It sees the main screen only, and uses your Claude plan.
- **Computer use** (Settings > Behaviour, off by default, Windows only) gives
  new chats on any provider tools to see your main screen and to click, move,
  drag, scroll, type and press keys in your apps. A chat has the tools from
  its start and uses them only when its task needs the desktop; a chat that
  was already open gets them when its session next starts. Each action
  answers with a new screenshot, so the agent sees what happened. Actions ask
  like any other tool, one kind at a time, and follow the chat's permission
  mode. Press `Esc` twice anywhere to stop every chat that is acting on the
  desktop. Switching it off stops the tools at once, for running chats too.
  Nova's own window is off limits, so an agent cannot answer its own
  permission cards. **Permission rules** has a Computer category:
  `Computer` is every action, `Computer(click)` one kind (screenshot, click,
  move, drag, scroll, type, key) and `Computer(app:chrome)` the app acted on,
  named by its program file without `.exe`, with `*` for any run of
  characters. A deny rule here always holds, whatever the permission mode. It
  sees only the main screen, cannot act on windows that run as administrator,
  and a screenshot still shows apps a rule denies.
- Rest the cursor on the number of tool calls in a chat's stats row to see how
  often it used each tool.
- The small ring by a chat's context percentage fills with the context used, out of the
  size at which Claude Code compacts that chat, such as 400K of a 1M window. Nova
  asks Claude Code for it at the start and end of every turn. Click it for
  a popup with each part's tokens and what is left. The parts show for running
  Claude chats; ended chats, subagents and other providers show only the total.
- Messages sent from the Claude app through Remote control show in the chat
  within a second or so. Chats on a remote machine do not show them yet.
- A message sent from the Claude app while the chat is working reaches the
  model at once instead of waiting for the agent to stop: Claude Code moves
  the tool that is running to the background and the agent reads the message,
  then carries on.
- Nova answers `/context`, `/status`, `/cost`, `/mcp` and other slash commands
  itself. `/btw` asks a side question while the turn keeps running, `/rename`
  names the session, and `/mcp login NAME` signs in to an MCP server in your
  browser, with no console window. A chat also shows the output of your `statusLine` command beside
  its stats.
- Agent messages are drawn from their Markdown: headings, bold, italic, lists,
  tables and inline code. A code block gets its own card with a copy button
  and coloured syntax. Links are underlined: click one to open it in the browser. Drag across a
  table's cells to select them, and `Ctrl+C` copies them as tab-separated
  rows.
- Replies also show Markdown images inline (click one to enlarge it), Mermaid
  flowcharts and sequence diagrams as pictures with a button for the source,
  and LaTeX maths typeset inline and as display equations, with no browser
  engine.
- A shell code block (`bash`, `sh`, `powershell`, `cmd` and the like, or a
  plain block that starts with `$ ` or a common command) has a Run button
  beside Copy. It runs the block at once, with any leading `$ ` dropped, in a
  small terminal that opens right under it: in the chat's folder and the shell
  from Settings > General > Terminal shell, on the remote machine for an SSH or
  WSL chat. The output is live and in colour, and the box grows with it to 14
  lines, then scrolls inside. Click it to type, so a yes or no question can be
  answered; `Esc` or a click outside gives the keyboard back to the message
  box. The row on top shows the command and `Running`, `Stopped` or the exit
  code, with buttons to stop it, run it again, move it to the Terminal tab and
  close it. Stop sends `Ctrl+C` and ends the command if it still runs 1.5
  seconds later. Several can be open at once. They keep running while you
  scroll or read another chat, end with the chat or Nova, and are not saved.
  Nova's own update waits for them. The button is not shown on other code
  blocks.
- A path, link or image in a reply that points at a video file (`mp4`, `webm`,
  `mov`, `mkv`, `avi`, `m4v`) is followed by a card: a frame from the video
  when `ffmpeg` is on the PATH, otherwise the file name, with a play mark. A
  click opens the video in the system player.
- A file path in a reply, such as `src/main.rs:957` or a Markdown link to a
  local file, is a link that opens the file in the chat's preview:
  Markdown as a formatted page, code in colour at that line, and images, PDFs,
  web pages and Office files too. Links from one Markdown file to another work
  there as well. The open button beside the address opens the
  file in your editor, at the line when `VISUAL` or `EDITOR` names VS Code,
  Cursor, Windsurf or VSCodium. On macOS and Linux, which have no preview,
  the link opens your editor directly.
- A web link in a chat opens in that chat's preview, beside the messages
  (Windows). `Ctrl` and a click opens your browser instead. claude.ai,
  claude.com and sign-in pages always open in your browser, and so do links
  outside a chat. Settings > General > **Open web links in Nova's preview**
  turns this off.
- `Ctrl+F` in the Messages tab searches the chat and marks every match. The
  counter counts matches, `Enter` steps to the match before and `Shift+Enter`
  to the one after.
- A Jupyter notebook reads as cells with their outputs, not raw JSON: when you
  click a notebook Read or NotebookEdit call, and when opened from the
  Files tab.
- A chat that runs a Workflow or messages teammates gets a **Workflow** or
  **Team** tab, with each phase's agents and every message between them.
- Pin a chat with its pin button or `Ctrl+P` to keep it open while you open
  others. Drag a chat by its title, and drag its edges to resize it; dragging
  the top or bottom edge of a collapsed chat opens its history. Click a chat
  to type in it, and press `Esc` to close it. Pinned chats open again the next
  time Nova starts, however old they are, and a pinned chat's strand is kept
  whole past **Finished strands fade after** and **Most strands in the scene**. An unsent draft comes back when
  the chat reopens, also after Nova restarts. Text typed for a new session is
  kept the same way when its box closes.
- Rest the cursor on the status icon, the pin or the chevron of a chat for a
  tooltip, and on a title or a table cell that is cut off to read all of it.
- A collapsed chat shows one line for the current step. Settings > Visual
  picks what it shows: the task in progress, the latest tool, file, words or
  error, or nothing.
- Images you sent show as pictures in Messages.
- Pictures a tool sent back to the agent, such as a screenshot or an image
  file it read, show in a row under the message that asked for them: up to
  four, or three and a **+N more** tile. Claude chats only.
- A click on any picture in a chat enlarges it inside Nova, over a dimmed
  window. `Esc` or a click beside it closes it, `Left` and `Right` or the
  side buttons step through the other pictures of that message, and **Open**
  hands it to its own app.
- Drop files on the window, or paste copied files or a screenshot with
  `Ctrl+V`, to put their paths in the message box. While you hold files over
  the window, a dashed box marks the chat they will land in; with no chat
  open, the prompt bar opens for them. A pasted image is saved as a PNG first
  and shows as a thumbnail above the message box. More thumbnails than fit
  stay in one row inside the card: the mouse wheel, or a sideways swipe on a
  touchpad, over the row scrolls it, and a new image scrolls it to the end.
- The orange button at the right end of every message box sends, exactly as
  `Enter` does. It is dim while there is nothing to send.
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
- **Reply to a part of a message.** Drag over an agent's words, on through its
  code, lists and tables and into its next messages, and click **Reply** at the
  end of the selection. `Alt+Q` and a right click on the message do the same;
  with nothing selected the right click takes the whole message. The quote
  becomes a chip above the message box: rest the pointer on it to read it, ✕
  removes it, and several keep their order. It is sent before your text as
  Markdown quote lines (`> `), and the sent message shows it as a quote, a long
  one cut over **Show more**. Quotes stay with their chat's draft, also after a
  restart (one over 4 MB is not saved then; your text is). A selection that
  crosses your own messages quotes only the agent's. A `/command`, `!command` or
  `#note` runs as always and leaves the quotes in the box for the next message.
- `Ctrl+G` opens the message in your default app for `.md` files. Each time
  you save there, the text comes back into the box; the row above it says
  **Editing in your editor**, with **Done** to take the text and stop and
  **Cancel** to put back what you had. Sending or closing the chat stops it
  and deletes the temporary file.
- `Ctrl+Shift+S` puts the draft (text, chips, quotes and images) aside and empties the
  box; **1 stashed draft** shows above it. The same keys bring it back, and it
  comes back by itself after your next message is sent. Each chat keeps its own.
- Every text field, the file editor included, has undo and redo: `Ctrl+Z`,
  `Ctrl+Y` or `Ctrl+Shift+Z`, a typed word at a time. With Vim keys, `u` and
  `Ctrl+R` in normal mode. While an agent asks for permission, `Ctrl+Y`
  allows it instead, and `Ctrl+Shift+Z` still redoes.
- Removing a schedule, a connector, an extra folder or a remote, or saving a
  change in Claude Code settings (a rule, a hook, an extra folder there), shows a
  notice at the top right with **Undo** for a few seconds, longer while the
  pointer is on it; `Ctrl+Z` does the same while no text
  field has anything to undo.
- With **Next prompt suggestions** on (Settings > Behaviour), Claude Code
  guesses your next message after each turn from the second one on, and it
  shows dimmed in the empty message box. `Tab` or `Right` takes it into the
  box; it is never sent by itself. Claude Code spends a few tokens on each guess.
- The bar's `☰` menu keeps most cards in three groups, each one card with its
  tabs on the left like Settings. **Library** has Artifacts, Skills, Plugins,
  Connectors, Permission rules and Claude Code settings. **Manage** has Background
  tasks, Scheduled prompts, Usage history, System, Installation and Devices.
  **Code** has Projects, Source control, Worktrees, Workflows, Memory, Cloud
  session and Import sessions. A row opens
  its group on the tab you used last; hotkeys, slash commands, `Ctrl+K` and
  pins open their tab directly. What you typed in a tab stays while you look at
  another.
- The search box at the top of the **Library** card (`Ctrl+F`) matches names and
  descriptions. The switch beside it says where it looks: **All** of the first four tabs, or
  only the open one; `Ctrl+F` again flips it. Results are grouped by tab with a
  count, and lists that are still loading join when they arrive. Click a tab's
  name to go there with the same words. A document opens, a plugin turns on or
  off, **Install** and **Add** work from the row, and a skill, marketplace, hook
  or server opens in its own list. The last rows search skills.sh or the MCP
  registry for the words, and only a click on them sends anything. `Esc` clears
  the box.
- The button right of the **Library** search box shows the order of the open
  list; click it for the next one. Artifacts sort by newest, name or type;
  Skills by source, name or last edit; Plugins by when they were added, name or
  the ones that are on first; Connectors as listed, by name, on first or by
  status with the ones that need you on top. Browse, Marketplaces and Hooks have
  their own orders. A row you switch stays in place until the pointer leaves the
  list. The orders last until Nova closes.
- **Artifacts**, a tab of the **Library** card, lists the documents your agents
  made and the pages they published to claude.ai, by chat, newest first. Click
  a document to open it in its chat's preview, or a chat's title to open
  the chat. Published pages open in your browser.
- Any row of the bar's `☰` menu can sit on the bar itself: rest on the row and
  click its pin, or press `P`. Pinned rows show as buttons right of the mode
  button, in the order you pinned them, as many as fit; the menu keeps them all.
  A tab you pinned before the groups keeps its own button.
- The session list (`Ctrl+B`, or the first row of the `☰` menu) searches and sorts every session. Its search
  also looks inside every transcript: matching lines show under "In
  transcripts", and picking one opens that session with the words marked.
  Matches in what was already indexed show at once; changed and new transcripts are read
  after them, a few at a time, and join in order. Nova indexes every transcript in the
  background after it starts, at low priority, and a newer query stops the older one.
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
- **Search everything**: `Ctrl+K` finds sessions by name and by what was said in
  them, beside every action and setting. Picking one opens the chat and turns
  the camera until its strand sits beside the card; a message opens at the
  words you searched for. In the Console layout it opens in the focused pane.
- **Message a subagent**: Nova asks the chat's main agent to pass your
  message on to the subagent word for word, through Claude Code's
  SendMessage tool. A subagent running in the background gets it at its next
  tool call, and a finished one starts again with it. Three ways: open the
  subagent and write in its own message box, by typing or with the microphone
  (slash commands, `!` and `#` are sent as plain text there, and voice chat is
  for main chats). Or the send button on a hovered
  subagent row in the session list (or `Shift+Enter` on a selected row) turns
  the row into a small message box; `Enter` sends, `Esc` closes. Or start a chat
  message with `@` and the subagent's name: typing `@` lists the chat's
  subagents with their type and state, then the folder's files. Spaces in a
  name are written as hyphens (`@Write-the-bucket-tests check the edge
  cases`), and case does not matter. A name that matches no subagent sends
  the message unchanged. The chat shows it as "to NAME: your text". This
  works only in Claude chats Nova runs, and only once Claude has given the
  subagent's id (a subagent that failed to start has none); the row's
  tooltip and the subagent's message box say when it cannot.
- **Needs you**: when an agent waits for a permission, an answer to a question or a plan approval, a bell with their count appears at the right end of the bar (it gives way first when the bar is narrow). Rest the pointer on it to see which agents and why; click it or press `Alt+U` to open them one after another.
- **Background tasks** (`Ctrl+J`, a tab of the **Manage** card) lists each agent's
  running tasks, with their live output and a button to stop them. When chats use
  the queue for heavy commands, it also shows which commands run and which wait,
  on the whole PC.
- **Scheduled prompts**: `/schedule every 30m PROMPT`, `/schedule 2h PROMPT`
  or `/schedule daily 09:00 PROMPT` runs that prompt on a timer. Typed in a
  chat it continues that chat, which keeps its context, model, effort,
  permission mode, folder and login; an ended chat is resumed. Typed anywhere
  else, or as `/schedule new every 30m PROMPT`, it starts a new chat each
  time, in the folder and with the settings in use when you set it.
  `/schedule here every 30m PROMPT` always means the open chat. If the chat
  is working or waits for you, the prompt waits in its queue, once, however
  many runs pass. If the chat is gone, cannot be resumed or is open in
  another program, or a new chat cannot start, the schedule stays and shows
  why, with **Try again**.
  `/schedule on ci-failed PROMPT` runs the prompt when something happens instead:
  `ci-failed`, `comment` (a new comment on an issue or pull request), `issue` (a new
  issue), `chat-done` (another chat in the folder or below it finishes) or
  `signal:NAME` (a program on this computer sends it over the status channel).
  The run gets your prompt, then what happened as quoted text. Nova asks GitHub once
  a minute through `gh`, only while such a schedule exists. Only people with access
  to the repository count, never strangers or forks, and your own comments do not.
  What happened while Nova was closed is not caught up. Events that come before
  the run starts are one run, and a schedule runs at most 5 times an hour.
  `/schedule` alone, or the **Scheduled prompts** tab of the **Manage** card,
  lists them soonest first. Each has a menu for **New chat each time**,
  **Keep one chat** (the next run starts a chat and later runs continue it)
  or **Continue this chat** (the chat the card was opened from), and a button
  to remove it; clicking one that continues a chat opens the chat. They run
  while Nova is open, the tray included. A run missed while Nova was closed is skipped,
  unless **Run missed schedules** is on under Settings > New agents: then it
  runs once when Nova opens. A run that was still waiting for its chat when
  Nova closed follows the same setting: it runs once, or its row says it did
  not run.

## External sessions

- Claude Code sessions started in a terminal show up as strands, read-only
  while they run.
- When Nova closed unexpectedly while chats were working, it offers **Resume** at
  the next start. That starts each of them again and tells its agent to check
  what is done and carry on. After an update this happens without asking.
- Once idle, send a message to resume one inside Nova. A message sent while it is
  still busy is queued and sent once it is idle. A long chat is read in the
  background first: your message waits in its queue and goes out when that is done.

> [!NOTE]
> Resuming forks the session. The original transcript is left untouched.

## SSH and WSL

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
- When the remote has no `claude`, or it is signed out, the Installation tab for that
  remote offers to install it with Anthropic's script
  (`curl -fsSL https://claude.ai/install.sh | bash`, only when you click) and
  to sign in there.
- When the connection drops, the chat says so; send a message to resume the
  session on that machine.
- A folder opened as a Windows path into WSL (`\\wsl.localhost\<distro>\…`)
  works like a folder on this PC. When that distro is not running, Nova starts
  it in the background first, says so, and starts the chat or sends your
  message once it is up, so the window never waits on WSL.

> [!NOTE]
> On a remote, extra folders of another machine and the worktree option are left out, Claude
> in Chrome is off (it drives this PC's browser), and only `CLAUDE_CODE_*`
> environment variables go along. Images reach a WSL agent through `/mnt/c`,
> but not an SSH one. `#` lines and Show in Explorer work for WSL folders only,
> through `\\wsl.localhost`. Other providers' CLIs run on this PC only.

## Alerts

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
- Turn off **Notifications** in Settings > Notifications, or in the tray menu, to
  stop them all, or pick below it which kinds show: permission requests,
  questions, plans ready for review, finished chats, chats stopped by an error,
  usage alerts at 60%, 75% and 90%, a usage limit reached or reset, Nova
  updates, and the one-time note that Nova still runs in the tray. A kind you
  skip shows no notification, does not flash the taskbar and is not in the list
  that arrives after quiet hours; what Nova says inside its own window stays.
  Switching one off also takes back the ones Windows still has queued or listed.
  A check for updates you ask for yourself always gets its answer. Nova
  registers itself for notifications under
  `HKCU\Software\Classes\AppUserModelId\joezhuo2.Nova` and the `nova-toast:`
  link type; the uninstaller removes both.

## Settings

- The gear at the left end of the bar, or `Ctrl+,`, opens Settings: the
  sections are listed on the left, their rows on the right. The search field at
  the top (`Ctrl+F`) filters the rows of every section.
- **Visual**:
  - **Reduce motion** holds the strands still, drops the decorative
    animation and shows a changed number at once instead of counting to it. It follows the Windows animation setting until you change it.
  - **Frame rate** caps how often Nova draws: 15, 30, 60, 120 or 240 fps, or
    **Adaptive** (the default), which draws at 60 fps while agents work, 15 fps
    while nothing moves, and at the display rate while you interact or zoom in
    close. A cap above your display's refresh rate draws at the display rate.
    From 3,000 strands Adaptive animates at 30 fps while you do not touch it.
    Motion moves at the same speed at every choice. Configs that turned the old
    **Adaptive frame rate** switch off now read as 240 fps.
  - **Hover tooltips** shows the card when you point at a strand (`Alt+H`).
  - **Empty scene hint** and **Cursor trail**.
  - **Bend space under the pointer** lets the stars part around the pointer,
    and **Bend strands under the pointer** lets a strand lean away from it.
    Both are on by default.
  - **Blinking stars** lets a star in the background blink now and then (on by
    default; Reduce motion stops it). **Star density** is Low, Medium or High.
  - The fade time of finished strands, the most strands in the scene, the
    current step line, and a strand colour for each model.
- **General**:
  - **Privacy mode** hides who you are and what you work on, for when others
    can see your screen. **When sharing** (the default on Windows) hides while
    Nova sees a screen share, **Always** hides all the time, **Off** never does.
    `Alt+Shift+P`, the tray menu and the palette switch between **Always** and
    the default.
    - Hidden everywhere Nova draws them, in notifications and for screen
      readers: chat titles, project and folder names, paths, email addresses,
      accounts and organisations, plan names, SSH servers and WSL distros,
      branches, pull request titles, repositories and authors, issue labels
      (GitHub's own, such as `bug`, stay), assignees and milestones, your user
      name, keys, passwords and tokens. Each name gets a stand-in such as "Chat 3" or
      "Project 2", the same one until you quit, also after a rename. A file name
      at the end of a path stays, and so do shared branch names such as `main`.
    - Messages stay readable. In them only email addresses, keys, passwords,
      account names and the user name in a path turn into `*`. The same goes for
      the terminal, where names you have in Nova are starred too.
    - The `@` menu lists subagents by stand-in, such as `@Chat-3`, and the
      message goes to that agent.
    - A rename starts with an empty field; `Enter` on it keeps the old name. A
      name you were typing when the mask turned on is starred, and so are names
      in a draft, until you click in the box or press a key.
    - Copy gives the real text (part of a stand-in copies nothing), search still finds real names, and nothing
      saved or sent to an agent changes.
    - An eye with a line through it, left of the window buttons, shows while
      it hides. Point at it for the reason, click it for the setting.
    - Not hidden: a name written in a message, what you type, a password
      that nothing marks as one or that is a plain word after "Password:", files
      open in the editor, pictures, web pages in the preview, and Windows' own dialogs.
    - **When sharing** sees Chrome, Edge and other Chromium browsers sharing a
      screen or a window, which covers calls made in them, and OBS while it is
      open, recording or not. It also looks for the sharing bars of Zoom, Teams
      and Firefox, but those were never tested. It cannot see the Discord app,
      Snipping Tool, or other programs that show no sharing bar: use
      **Always** for those.
    - Nova cannot see screen shares on macOS and Linux, so there the choices are
      **Always** and **Off** (the default).
  - **Let other local apps show and answer chats** (off by default) lets a
    program signed in as you, such as Luma's taskbar, connect to Nova on this
    computer.
    - It sees the chats Nova runs, newest 100: title, project folder name,
      provider, model, status, and the open permission request or question. It
      also sees the usage limits of each login. Chats running in your own
      terminals are left out, and so are messages and files.
    - It can allow or deny a request, answer a question and open a chat in Nova.
      A request that was already handled is refused, never applied to a newer one.
    - While privacy mode hides, it gets the same stand-ins that Nova shows.
    - Off ends every connection at once. Each time you turn it on, programs need
      the new key Nova writes to `status-channel.json` in its settings folder.
    - Only one window shares its chats: the first one with the switch on.
  - **Auto update** and **Launch at login**, which starts Nova in the tray when
    you sign in to Windows.
  - **Vim keys in the message box**: `Esc` leaves insert mode, and normal
    mode has `h j k l w b e 0 ^ $ gg G`, `i a I A o O`, `x`, `dd`, `dw`, `D`,
    `cc`, `cw`, `C`, and `u` and `Ctrl+R` to undo and redo. A second `Esc`
    stops the agent or closes the chat.
  - **Tool calls in the Messages tab** (on by default) shows each tool call
    under the message it followed and hides the Tool calls tab.
  - **Open a new chat's card when you send it** (on by default). Off sends
    the prompt and leaves only the new strand, or the new row in Console's
    session list, for you to open.
  - **Keep the PC awake while agents work** stops the computer from going to
    sleep for as long as an agent is working; the screen can still turn off.
    macOS runs `caffeinate` for it and Linux `systemd-inhibit`.
  - **Expand thoughts, tool calls and hook notes** (Behaviour, on by default).
    Off folds everything between two messages into one row, such as "2
    thoughts, 5 tool calls", in every chat at once. A row you open or close
    yourself stays that way until Nova closes. Requests that wait for you are never folded.
  - **Cost estimate** (Behaviour, off by default) shows what a Claude or Codex
    chat would cost at API prices, like ~$0.42, when you rest the cursor on its
    token count. It counts
    input, output, cache reads and cache writes by model, subagents included,
    from the whole transcript, so a resumed chat keeps its total. It is not what
    a subscription is charged. A chat that used a model without a known price
    or service tier shows no number.
- **Voice** (Windows only), the last section, for dictation and voice chat.
  **Microphone** is the system default or one you pick; if that one is not
  connected, Nova says so and listens to the default. **Pause that ends a
  phrase** (0.5 to 3 seconds, 0.8 at first) is also when voice chat sends what
  you said. **Reading voice**, **Reading speed** and **Reading volume** set how
  replies are read aloud, and **Try the voice** plays a sentence with them.
- **Notifications**:
  - **Notifications** is the switch for every toast and taskbar flash, with one
    switch for each kind under it (see [Alerts](#alerts)). All are on by
    default. **Alert sound** plays the Windows sound with each toast.
  - **Notifications from subagents** covers a subagent that needs permission.
    **Notifications from agents you did not start** covers `claude -p` and SDK
    runs started by scripts, tests or other agents, and chats that another chat
    started. Both are on by default; a chat you start yourself always notifies.
  - **Hold notifications while an app is full screen** (Windows) and **Quiet
    hours**, typed like `22-7` or `22:30-07:00`, hold notifications back.
    When the quiet time ends they arrive as one notification that lists them;
    a single held one arrives as itself, buttons included. One for a chat you
    opened or a request you answered in the meantime is dropped.
- **Hotkeys**: click a row and press new keys to rebind it. The `[hotkeys]`
  table in `config.toml` can set them too.
- **Claude Code settings**, a tab of the **Library** card, edits
  `settings.json` at user, project and local level. Its pages: **General**
  (model, effort, permission mode, output style, the command sandbox),
  **Permissions** (allow, ask and deny rules), **Environment** (variables) and
  **Subagents** (create and edit them).
- **Permission rules**, a tab of the **Library** card, holds Nova's own deny, ask and
  allow rules, checked against every provider's permission requests before one
  reaches you. Deny wins over ask, and ask over allow. A deny answers the
  provider and leaves a line in the chat that names the rule; an allow answers
  at once and marks the tool row. A pattern is written like Claude Code's:
  `Bash(cargo test:*)`, `Edit(src/**)`, `Read(~/.ssh/**)`,
  `WebFetch(domain:example.com)`, `Preview(example.com)`, `Computer(app:notepad)` or `mcp__github__*`, and a rule counts
  everywhere or in one folder. A command made of several parts is allowed
  only when every part matches an allow rule. **Always allow** on a request
  also saves a Nova rule for that folder. Nova only sees what a provider asks
  about, so a provider's own auto mode or allow rules skip these rules: they
  are a convenience, not a sandbox. They are apart from the Claude Code rules
  in `settings.json` and live in `%APPDATA%\nova\rules.toml`.
- **Connectors**, a tab of the **Library** card, lists every MCP server and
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
  With Settings > Behaviour > **Share MCP servers and skills with every CLI**
  on (off by default), a user server's row gets a **Share** chip that writes
  it into the config file of each other provider CLI that is on (Codex,
  opencode, Kiro, Copilot, Gemini, Qwen, Antigravity), leaving the rest of the
  file as it was, and shows how many CLIs have it. **Take back** removes only
  what Nova added, and never an entry you changed since.
- **Installation**, a tab of the **Manage** card, walks through Install, Sign in and Done. **Install** runs
  Anthropic's installer (`irm https://claude.ai/install.ps1 | iex`) in a
  hidden PowerShell and shows its last lines; a failure shows the error and
  **Retry**. **Sign in** runs `claude auth login` with no console window: your
  browser opens, and if the page shows a code, paste it into the card.
  `/login` and the bar's sign-in button open the same step. Done shows the
  installed and the newest version; **Update** runs `claude update` hidden.
  It also shows your Claude plan (and your Codex plan, when Codex is on), and
  **Change plan** opens the plan page in your browser.
  Nova never updates the CLI by itself. Starting an agent while the CLI is
  missing opens the card.
  Each other provider that is on in Settings > Providers has a row under
  these steps that says whether its CLI is installed and signed in, with
  **Download** and **Sign in**, and shows the CLI's version. When its npm
  package or its own update check names a newer version, the row says so and
  **Update** runs the CLI's own update command hidden (`codex update`,
  `kiro-cli update`, `opencode upgrade` and so on; Gemini is reinstalled from
  npm). Antigravity has no way to ask, so its **Update** is always there.
  Providers update at the same time, each with its own progress, result and
  error on its own row; CLIs that install through npm go one after another
  (the waiting one says so), and with two or more updates out an **Update all**
  row starts them. When an update ends Nova reads the version again: the row
  says "Updated to X", or fails with "Still X after the update; close its
  running chats and try again" and the last line the CLI printed, and the
  message stays until the next try. Claude's own **Update** does the same, and
  sign-in and sign-out wait for it. **Download** says whether it opened a
  console or a page; the row shows the new version by itself once the CLI is
  found. **Check again** looks all of them up again.
- **Devices**, a tab of the **Manage** card, lists this computer, the SSH and WSL
  machines you added under **Remotes**, your phones and tablets, and your
  simulators and emulators, and says which are on. Click one for its details,
  as far as it can tell: system, processor, memory, free disk, graphics,
  battery, how long it has been up and its Claude version. Nova looks when you
  open the tab and when you click the refresh button. It never asks for a
  password there: a machine that needs one says so. A stopped WSL distro stays
  stopped until you click **Check**. Android phones and emulators show through
  `adb` when it is installed, with USB debugging on; without it Windows names
  only the phones connected by USB. iPhones, iPads and iOS simulators show on a
  Mac with Xcode.
- **Memory**, a tab of the **Code** card, also opened by `/memory`, lists every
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
  With Settings > Behaviour > **One instructions file for every CLI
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
- **Projects**, a tab of the **Code** card, keeps folders with their own
  instructions, files, defaults and coordinator: see [Projects](#projects).
- **Source control**, a tab of the **Code** card, lists the GitHub pull requests
  and issues your agents made, commented on, viewed, closed or merged, with the
  title, state, project, chat and time of each. Click **Time**, **Project** or
  **Number** to sort, and again to turn the order around. A pull request
  opens in Nova and an issue in your browser; the buttons open the chat or
  GitHub. Nova finds them in `gh` commands and links in the chats it shows, and keeps the newest 500. Titles
  and states come from the GitHub CLI (`gh`) while the tab is open.
- **Pull request review** opens from Source control, the Dashboard, a chat's
  branch menu or **Open pull request** in its `...` menu. It shows the
  description, state, branches, checks and reviews, and the changed files with
  added and removed lines. Mark a file **Viewed**; the mark goes away when the
  file changes. Click a line to comment on it, or drag over several. Existing
  review threads stand under their lines, and resolved ones are folded. Your
  comments stay on this PC, also after a restart, until **Finish review** sends
  them as one review: Comment, Approve or Request changes. You can only comment
  on your own pull request. If the branch got new commits, Nova says so before
  it sends anything, and your comments move with their lines. A comment whose
  line is not certain any more asks for a new place: **Place it**, then the
  line's number. You can close the card or open another pull request while a
  review is sent: a notice tells how it ended, and what you typed meanwhile
  stays. When GitHub does not answer, the card keeps saying that the review may
  or may not be there until **Send again** gets through or you choose **It is
  there**. A comment you began in one file stays in that file when you begin
  another one in a second file. If the saved reviews cannot be read, Nova keeps
  a copy of the file and says where. **Review with an agent** starts a chat with the Review specialization that gives its findings
  there and posts nothing. It needs the GitHub CLI (`gh`), signed in.
- **New issue** in Source control or the command palette, or `/issue TITLE`,
  opens a form: repository (your projects, the current one
  first), title, Markdown description, labels, assignees and milestone. **Template**
  fills in one of the repository's Markdown templates and keeps text you wrote.
  Labels, assignees and milestone need the right to sort issues there. The
  draft stays after a restart until **Create issue** sends it or you clear it.
  When GitHub does not answer, the form keeps asking until **Create again** gets
  through or you choose **It is there**, which keeps what you wrote after it.
- **Worktrees**, a tab of the **Code** card, lists the extra git worktrees of
  your projects and of the folders your chats run in: branch, changes that are
  not committed, last change and the chat that works there. Sort by **Time** or
  **Project**. The buttons open the folder, start a chat there, or remove the
  worktree after a second click. Git refuses while it has changes, the branch
  stays, and files git ignores go with the folder. SSH and WSL folders are left
  out.
  **Clean up** does this for all finished threads in one step. Nova first checks
  each resolved thread's worktree: its work must be in the main branch (also
  after a squash merge or a cherry-pick), nothing may be uncommitted or
  untracked, and no chat may still work there. The card then lists what goes
  (folder, branch and the ignored build and test folders in it) and what stays,
  with the reason; **Remove** deletes exactly that list. Nova compares with the
  main branch as this PC knows it and does not fetch. Only worktrees in
  `.claude/worktrees` that belong to a thread are ever removed, and links that
  lead out of them are not followed.
- **Skills** and **Plugins** are two tabs of the **Library** card. Skills has
  the pages Skills and Browse; Plugins has Plugins, Marketplaces and Hooks.
  **Skills** lists your skills (`~/.claude/skills`), the project's
  (`.claude/skills` in the bar's folder) and, read-only, the ones installed
  plugins bring, each with the name and description from its `SKILL.md`; a
  broken one says what is wrong. Click a skill to list its files and edit any
  of them in the card (`Ctrl+S` saves). **Create a skill** takes
  `name: what it does and when to use it` (lowercase letters, digits and
  hyphens), writes `<name>/SKILL.md` with a starter body in the scope its chip
  shows (User or Project) and opens it. **Delete this skill** asks once more,
  then moves the whole folder to the Recycle Bin. **Browse** opens on the most
  installed public skills on [skills.sh](https://skills.sh); type in the card's
  search box and pick **Search skills.sh** to find skills there and plugins in
  your marketplaces. **Install** on a skill
  copies it into your skills folder with `npx skills add` (needs Node.js), and
  on a plugin runs `claude plugin install` for you. A skill you already have
  says Installed. Read a public skill before you use it: it runs with the
  agent's permissions. **Plugins** has a switch
  for each plugin at user, project or local level: a plugin that is not set at a
  level shows what the level below says, and switching it back to that removes
  the setting again. It searches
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
- `/logout` asks once more in the Installation tab, then runs `claude auth logout`
  with no console window.
- `/doctor` opens the **Doctor** card. It checks, off the UI thread, the CLI and
  its version, whether an update is out, the sign-in and its method, whether
  the user, project and local `settings.json` parse, the MCP servers' state,
  Git and the GitHub CLI, and Nova's own `config.toml`. Each check shows ok, a
  warning or a problem with a one-line fix. Below them is the text the CLI's
  own `claude doctor` prints, run hidden. **Run again** (or `Enter`) checks
  everything again. For a folder on a remote, only this PC is checked.
- **Release notes**, in the bar's `☰` menu or `/release-notes`, lists the
  versions on the left and their notes on the right. Click a version to go to
  it; the list marks the one you are reading. The search field at the top
  (`Ctrl+F`) keeps the versions that contain the text and highlights it. Two
  pills over the list pick the source.
  **Nova** shows the changelog built into this version, newest first, with the
  running version marked. **Claude Code** shows the newest entries of the
  CLI's `CHANGELOG.md` from github.com/anthropics/claude-code (up to 25
  versions or 120 KB), with the installed version marked. It is downloaded once a day into
  `%APPDATA%\nova\claude-changelog.md`; offline, the saved copy shows, or a
  line with **Retry**. Links open in the browser only when clicked.
- **Send feedback** in the bar's `☰` menu, or `/feedback`, opens a new
  issue on Nova's GitHub page in your browser, filled in with the Nova,
  Windows and Claude CLI versions and an empty "What happened" section; text
  after the command becomes its title. Nothing else goes in the link: no
  paths, folders, session names, account or transcript. You review and submit
  it there.
- **Report a bug** in the bar's `☰` menu, or `/bug TITLE`, shows the details of
  your Nova: its version, your system, graphics card and window, the CLI
  versions it knows, a few settings, and the end of its log with the last
  crash. Paths, names, chat titles, email addresses and keys are taken out, and
  an error that may quote a chat is left out. **Copy** copies the text; **Open
  issue** copies it and opens a new issue on GitHub with the versions filled
  in, where you paste the rest and submit.
- **About Nova**, the last row of the bar's `☰` menu, shows the version you have
  and your system, with an icon that copies both, and links to the source,
  releases, privacy page and licence.
- `/vim` turns Vim keys in the message box on or off.

## Usage and tray

- The rings' tooltip says when a limit is full at the pace of the last hour (of
  the whole window for the weekly limit), or that it lasts until the reset.
- The bottom bar shows usage as two rings, the 5-hour window inside and the
  week outside. Each turns yellow past 60%, amber past 75% and red past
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
- **Dashboard**, in the bar's `☰` menu, shows the most important lines of the
  other cards in one place: your plan limits with today's tokens, agents that
  need you, background tasks, the next scheduled prompts, working agents, how
  busy the computer is, which agent CLIs have an update and what this version
  changed. The **System** section shows the four rings of the System card in one
  row. Click a line to open that chat or task, or a
  heading to open its full card. **Edit** switches sections on and off and
  moves them up or down (`Shift`+`↑` and `Shift`+`↓`). Three sections start off:
  **Recent artifacts**, **Pull requests and issues** (open ones first) and
  **Worktrees**; a click opens the document, the page on GitHub or the folder. They
  use what their full cards load, no more often than those do. While it is open, today's
  tokens are counted again every 10 minutes.
- **Usage history**, a tab of the **Manage** card and opened by `/stats`, charts
  the tokens of every Claude Code session on this computer: per hour for today,
  per day for the last 7 or 30 days, or all time per week or month, stacked by model. Below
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
  Above the rows of **By provider** and **By project** a ring chart shows the
  shares: providers by sessions, projects by tokens, the five largest and an
  **Other** slice, with the total in the middle. Rest the pointer on a slice
  to bring it forward and see the same details as its row. The ring and the
  share bars use the strand colours: each share is split into bands by the
  models behind it, so a colour means the same model everywhere.
- **System**, a tab of the **Manage** card, shows how busy this computer is: rings for
  the processor, memory, the disk of your home folder and the graphics card,
  with exact figures on hover. Below them is what each chat uses, counting its
  CLI and everything that CLI started: processor, memory, reads and writes per
  second and graphics. **By project** adds up the chats of one project folder.
  Chats on SSH and WSL machines, cloud sessions, and terminal sessions of
  other CLIs than Claude Code are left out, and the card says how many working
  ones that is. Nova measures about every 1.5 seconds, and only while the card
  is on screen. A ring reads "–" where the system gives no number: on Linux the
  graphics ring needs an AMD card, and only Windows gives graphics use per
  chat. macOS gives no reads and writes per chat. On Windows, reads and writes
  include pipes and the network.
  The **Detailed** switch under the rings, off by default (`system_details` in
  `config.toml`), adds the load of each processor thread, clock speeds,
  temperatures, power, fan speeds, disk and network throughput, and more about
  a ring when the pointer rests on it. Nova asks for no administrator rights and
  installs no driver, so a figure the system does not give is left out:

  | | Windows | Linux | macOS |
  |---|---|---|---|
  | Processor | load per thread, clock, power (where Windows has an energy meter), model, processes, running time | load per thread, clock, temperature, model, load average, processes, running time | model, load average, processes, running time |
  | Memory | type, speed, committed | swap | swap |
  | Home disk | read and write, busy time, temperature | read and write, busy time, temperature with a single drive | – |
  | Graphics, per card | load, clock, temperature, fan, share of full power, memory | AMD: load, clock, temperature, fan, power, memory; Intel: clock | load, memory |
  | Network, battery | throughput; battery power | throughput; battery power; case fans | throughput |

  Windows gives ordinary programs no processor temperature, so Nova shows none
  there.
- **Create insights report** in the Usage history card, or `/insights`, runs Claude Code's
  own `/insights` in the background (`claude -p /insights`) and opens the
  report it writes under `~/.claude/usage-data` in your browser. It uses
  tokens from your plan and can take a few minutes.
- Close hides Nova to the tray, and agents keep running. Quitting or updating
  while agents work, or while a file in the editor has unsaved changes, first
  shows a card that says so: **Quit** or **Update**, or **Not now** (`Esc`). Enter alone does not
  stop them.
- Opening Nova again while it runs shows the window that is already open.
- `Ctrl+Alt+N` shows or hides Nova from anywhere in Windows.
- Right-click the tray icon for Show, switches for **Notifications**, **Quiet
  hours** and **Launch at login**, the update item and Quit. Quiet hours come
  back as you last set them, or 22:00 to 07:00 the first time. **Up to
  date** checks GitHub for a new release; with automatic updates on, Nova also
  checks at start and every 6 hours. **Update found** downloads the
  installer, closes Nova and installs it. A download button also shows beside
  the `☰` menu when an update is found, and the More menu's **Check for updates**
  row does the same as the tray item.
- Nova follows the Windows text size and contrast theme settings.

> [!TIP]
> Usage numbers refresh while an agent launched from Nova is running.

## Long-term notes

**Settings > Behaviour > Long-term notes** takes any folder with Markdown files,
an Obsidian vault included. It is off until you choose one. A project can use
its own folder instead (the project's **Settings** tab). Subfolders you add to
the list, and names that start with a dot (`.obsidian`, `.git`, `.trash`), are
never read.

- **Search and read**: the **Notes** tab of the **Code** card searches the notes,
  best matches first, and opens a note at the matching heading, to read or edit.
  With no search it lists every note. Notes over 1 MB, and those past 20,000
  files or 64 MB in all, are left out, and the tab says how many.
- **Agents**: new and resumed chats of every provider get `notes_search` (short
  matching parts, never whole notes), `notes_read` (one note or one heading,
  20,000 characters at most) and `notes_propose`.
- **Proposals**: when a goal is met, a coordinator resolves a thread, or a chat
  with shared memory sets a goal for its next task, Nova asks
  the agent for what is worth keeping: a new note, an addition, a change, or
  "looks outdated". Proposals wait in the Notes tab, also after a restart, with
  the exact lines that change. **Accept**, **Edit** or **Skip** each one; Tab
  moves between the buttons. An outdated note can be opened, kept or deleted.
- **Keep and update notes without asking**, off by default, saves new notes and
  changes at once and tells you. Removing a note, or most of its text, always
  asks.
- A note that changed on disk is never overwritten: Nova says so and shows the
  change against the note as it is now. Front matter and line endings stay, and
  a deleted note goes to the recycle bin.
- **Search by meaning** downloads a small English model (31 MB) that runs on this
  PC and also finds notes, and entries in agents' shared memory, that say the same
  in other words. Without it, search matches words.

## Lessons

**Settings > Behaviour > Learn from mistakes** (off by default) lets agents get
better at your projects the more they work on them.

- **What Nova notices**: every follow-up you type of four words or more, with the
  end of what the agent had said before it; going back to an earlier message or
  undoing changes; a command that fails and then works another way, also when a
  pipe hid the failure; checks, a checker or CI that find faults; a commit that
  is reverted. A denied request or a stopped turn counts only together with
  something else.
- **What it learns**: when the turn ends, Claude Haiku reads only those moments
  and writes at most two short lessons, or none. Most follow-ups hold none. This
  uses a little of your Claude plan, at most 40 calls a day and 30 of them for
  plain follow-ups, also for chats on other providers.
- **What it is worth**: in tests on a project it was never tuned on, agents
  repeated 14% of the mistakes they had been corrected on, against 87% without
  it. [How that was measured](specializations/lessons.md).
- **You decide**: lessons wait in the **Lessons** tab of the **Code** card, also
  after a restart. **Accept**, **Edit** or **Skip** each one. What you said
  yourself, such as "never run cargo fmt here" or "customers get dates written
  out", is proposed at once. A lesson
  Nova works out by itself is proposed after it shows up in a second chat. A
  skipped lesson is not proposed again.
- **Accept lessons without asking**, in the same settings and off by default,
  uses new lessons at once, also as a permission rule, a line in `NOVA.md` or a
  skill, and a notice says so. Lessons that already wait stay for you, and one
  that cannot be used waits too. You can remove any of them in the Lessons tab.
- **How it is used**: an accepted lesson is told to later chats of every
  provider when its project, words or files match, once per chat. The chat does
  not show it. It can also become a permission rule that denies a command, a line
  in `NOVA.md` (with **One instructions file for every CLI** on) or a skill.
- **When a mistake comes back** after its lesson was told, Nova counts it and,
  on every second time, proposes a clearer or stricter version. A lesson no chat
  needed for 100 new chats is retired, and you can use it again.
- Switched off, Nova notices nothing and tells chats nothing; your lessons are
  kept. Rules, `NOVA.md` lines and skills you accepted stay until you remove them.

## Projects

**Projects**, a tab of the **Code** card, lists folders you keep as projects. **Add a
folder as a project** picks an existing folder; **New project** takes a name and
creates `Documents\Nova\<name>`, and its **Folder** button picks another parent
folder, which Nova remembers. Opening a project sets the bar's folder and its
defaults. Projects live in `config.toml`; **Remove** asks first, only
forgets the project (with Undo) and never touches its folder.

| Tab | What it holds |
|---|---|
| Instructions | The folder's `CLAUDE.md`, read at the start of every chat there |
| Pinned files | Files sent as `@path` mentions with the first message of every new chat in the folder; the chat shows that message without them. Click one to preview, edit and save it there |
| Memory | Every memory file Claude loads there, to edit, create and delete |
| Settings | Default model, effort and permission mode, a daily and a monthly budget, the project's other folders, and its own long-term notes folder |
| Design | The project's own design system: a filled field wins over the one in Settings > Behaviour, an empty one uses it. A design file in the project, such as `DESIGN.md`, is read first by agents and wins over the fields; agents are told its full path (in a worktree, the worktree's own copy) once the file is there. It counts in all folders of the project and their worktrees, also while the switch in Settings is off. **Reset** clears the project's own values (with Undo), and the switch turns the design system off for this project |
| Threads | The coordinator, its task list, the threads it started, and other chats in the folder |

### Coordinator and threads

**Start** on the Threads tab, or `Alt+L` with the project's folder on the bar or
one of its chats open, opens the prompt with **New coordinator of** and the
project's name. Your first message starts it: a Claude chat that splits what
you ask into threads, each a normal chat of its own. Tell it the goal and it
starts the threads, reviews what they report and posts an update when one
finishes, fails or needs you. Ask it in the chat for more or fewer updates.

- It needs no switch: a coordinator can always start chats, at most 20 open at
  once, on any model, account or folder Nova knows. It must itself run on a
  Claude model.
- Threads that edit one repository at the same time can each get a git worktree,
  on every provider. Claude makes its own; for the others Nova makes it beside
  Claude's in `.claude/worktrees`, from the commit your folder is on. **Worktree
  per session** now also applies to those providers.
- `join_threads` merges the commits of finished threads into one combined branch
  (`nova-joined-<project>`, in a worktree of its own) and runs the test command
  the coordinator gives there. A merge that conflicts is undone and its files are
  named. Your checkout, the main branch and remotes are never touched.
- When two threads change the same function in two worktrees, Nova warns both
  and the coordinator, once per pair and function. It looks when a turn ends or a
  thread commits. A thread can also say which files it is about to edit
  (`edit_files`): others who edit or announce the same file get a warning, never
  a lock, until its turn ends or an hour has passed.
- Heavy commands such as builds can wait in one queue for the whole PC, across
  chats and Nova windows (`heavy`). **Settings > New agents > Heavy commands at
  once** sets how many run together (2 at first). Chats follow it by agreement,
  Nova does not enforce it. A place frees itself when its chat ends, after its
  time limit (20 minutes unless the chat says otherwise), or when its Nova
  window is gone.
- **Settings > New agents > End idle chats after** (5 minutes at first, 0 is never,
  `idle_end` in `config.toml`) closes the agent of a chat that has done nothing for
  that long, with the MCP servers it started, which frees their memory. The chat stays
  where it is, and your next message resumes it, a few seconds slower. A chat stays
  open while it works, waits for you, has background tasks, a goal, a review loop, a
  queued message, a place in the line for heavy commands or a wake-up it set itself,
  while a chat it started works, has background tasks or still owes it a report, or
  when you turned Remote control on for it by hand. A chat that is remote only by
  default does end, and leaves the phone until you write to it in Nova. Dispatch
  from phone keeps running.
- **Settings > New agents > CPU limit for agents** (Windows, 0 at first, which is no
  limit, `cpu_limit`) caps the processor all agents and what they start, builds
  included, use together, as a percent of the whole computer. A change applies at once.
  Agents inside WSL or on another machine are not counted.
- `list_targets` and `start_chat` suggest a model by how hard the task is and
  what is left of each plan. Nova never switches the model by itself.
- Nova tells the coordinator once when all checks of a commit on its or its
  threads' pull requests pass, with that commit.
- `clean_up` is the coordinator's version of **Clean up** in the Worktrees tab. It
  only lists until the call names exactly the worktrees that are ready.
- Threads start in Eco mode with the quality rules unless another mode is on
  or picked, and with a specialization that fits. Once a thread changed something
  you can see or that runs in the background, the coordinator starts a thread
  titled `Check: <thread>` in the same folder or worktree. It changes nothing.
  Nova reminds the coordinator
  once when a thread changed files other than docs and has no check. **Settings >
  Behaviour > Give a coordinator's threads Eco mode and these rules** turns all of this off.
- **Results.** A thread on any provider ends its job with a fixed form: the commit,
  the tests that ran with their result and system, faults, what nobody checked
  and what needs you. Nova refuses a commit that is not in the thread's folder,
  saves the result to the shared memory's tests and keeps it with the thread
  after a compaction or a restart. If the form is missing, Nova asks for it once,
  then passes on the last reply and says it had no form. While a thread's own
  background command or subagent still runs, Nova waits first: 10 minutes at most
  for a command, so a dev server holds nothing up for good. A thread
  that needs you, such as to approve a release, gives its form at once and again
  when the job is done. Agents skip a test that already passed on the same commit and system with nothing uncommitted; tests
  before a release always run.
- **Check loop.** Nova sends a checker's faults to the thread that built it and the
  fix back to the checker, whichever providers they run on, so the last fix is
  always checked. After two rounds with faults left it pauses and the
  coordinator decides. The coordinator gets one line per round, then the result
  with the fixes and what changed since the last check. The loop stops, and the
  coordinator hears why, when you stop, resolve or write to one of the two
  chats, pause the project, or a chat fails or hits a usage limit. If Nova closes
  during a loop, the coordinator hears that it stopped when it next runs, and a
  message to the chat whose turn it was lets the loop go on.
- When the building chat is long (60% of its context) or was compacted, the fix
  starts in a fresh chat in the same folder or worktree, from the result and the
  faults. It takes the old chat's place on the Threads tab; the old chat stays in
  the session list and says so.
- **Tasks.** The coordinator keeps one list per project, shown at the top of the Threads tab: each task is
  **In progress**, **Ready**, waiting for others or **Done**. Of the finished ones only the last three show. A task becomes ready
  by itself once all it waits for is done, and the coordinator is told. Resolving
  a thread finishes its task. A click on a task opens its thread.
- Threads are grouped as **Ready for review** (an open pull request), **Waiting
  on you** (a question, a permission or a failure), **Working**, **Landing** (a
  pull request with auto-merge on), **Idle** and **Resolved**.
- **Resolve** marks a thread as done and ends its process. A message to it, or
  **Reopen**, brings it back. The coordinator can resolve threads too.
- The coordinator and its threads share one memory for the project, in
  `.nova/context/project`, whether or not shared memory is on for other chats.
  With it on, the project's other chats share its facts, failed attempts and
  blockers.
- When the coordinator resolves a thread, Nova asks it to retire entries that
  are outdated and, once no thread is working, to save what later sessions need
  where your own instructions keep long-term notes. **Resolve** on the Threads
  tab does not ask for this.
- Nova remembers the coordinator and its threads after you quit. Send the
  coordinator a message to carry on; it can reopen its threads itself.
- **New**, or `Alt+L` again, starts a fresh coordinator that takes over the threads. The old chat
  stays in the session list.
- **Make coordinator**, in the specialization menu on the bar, on a right click of
  a chat's row in the session list and in `Ctrl+K`, turns a Claude chat you already have into the
  coordinator. It keeps its messages and restarts in place once its turn and
  background tasks end. It uses the project that holds its folder, or makes one
  named after the folder, and takes over the threads of an earlier coordinator
  as **New** does. A chat with a long history is read in the background first,
  and a notice says so. A chat you did not name is titled after the project. Threads,
  subagents, cloud sessions and chats over SSH or WSL do not offer it.

### Pause

**Pause** stops the coordinator and its threads, and holds messages, new threads
and the project's scheduled prompts. Your own chats in the folder keep running.
**Resume** tells the coordinator which threads were stopped, so it can carry them
on.

### Budget

The project's Settings tab has a **Daily budget** and a **Monthly budget**. When
the chats in its folder reach one, they take no messages and no new chat starts
there until the next day or month, and a notice says so. Nova estimates the
spend at API prices from the session files on this PC and looks again after each
turn, so a running turn can go past the budget.

### Several folders

The Settings tab can add more folders to a project. New chats in the main folder
can read and edit them, and the coordinator can start threads in them.
