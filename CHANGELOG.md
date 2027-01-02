# Changelog

## [0.8.13] - 2027-01-01

**Added**

- **Control the computer by voice.** Hold `Ctrl+Alt+V`, say what you want ("open the browser and search for flights") and let go. Claude clicks, types and scrolls for you, and a small pill shows what it is doing. It asks before it sends, buys or deletes something. Windows only, on the main screen, and it needs Claude.
- **Interrupt a voice chat.** Start speaking while Nova reads an answer aloud and it stops and listens.
- **Schedules that start when something happens**, such as a new issue or a failed check on GitHub, with `/schedule on`. Only people with access to the repository can start a run, at most 5 an hour, and only while Nova is open.
- **Cloud sessions on Codex, Kiro and GitHub Copilot**, next to Claude. Pick one in the Cloud card, or type `/cloud kiro: <task>`. Copilot opens a pull request.
- **Archived folders** have a group of their own at the end of the session list, with their subfolders and sessions.

**Fixed**

- An opened tool call shows the whole call. Long commands were cut to one short line.

## [0.8.12] - 2027-01-01

**Fixed**

- **"Tell me when it needs me."** A coordinator was closed as idle while a thread it waited for still watched something in the background, such as a release, so the thread's report reached nobody until you wrote again. The coordinator now stays open until the thread is done.
- A chat that waits for its turn to run a heavy command is no longer closed as idle, which lost its place.
- A thread that waits for your approval is told to report it at once. Before, its report could be held back for 10 minutes.

## [0.8.11] - 2027-01-01

Fixes only: a pass over every known fault and weak spot.

**Safer**

- **Preview.** When you agree to a click or a fill, Nova checks that it is still the same control on the same site before it acts, clicks once, and refuses what a frame or another element covers. Files behind an Ask rule ask you first, and files on another computer stay closed. Web pages can no longer open local files or your browser by themselves. Site rules treat different spellings of one address as the same site.
- **Permission rules** see through more spellings of a file name on Windows. Joining threads with a test command now follows your rules for that command, and "always allow" is not offered for it.
- **Instructions and memory.** A project's instruction files cannot bring in or overwrite files outside the project. Shared memory that came with a repository is marked as not written by you, and pictures from the web are not loaded in its preview.
- **Git.** Nova no longer runs helper programs a repository names for its status, does not follow a `.git` file to another computer, and takes a folder for a worktree only when the main repository says so too.
- A chat's text cannot pass for a message from Nova, and only what you wrote yourself attaches pictures and PDFs.
- If Nova's settings file cannot be read, new chats ask for permission instead of starting in Auto.
- On Linux and macOS, scratch folders moved from the shared temporary folder to your own cache folder.
- Messages to a closed chat count against the limits on open chats and strands.

**Fixed**

- **Projects.** The combined branch follows the project's folder and holds only the threads you asked for. Projects with similar names get branches of their own. Files a test leaves behind are removed.
- **Cleaning up worktrees** checks again at the moment you press Remove, names or counts every ignored file that goes, and keeps work that main took back.
- **Builder and checker.** Rounds go on counting after a pause, what was not checked or needs you reaches the coordinator, new files that were never added count as uncommitted, and resolving a thread tells the coordinator which tasks are ready.
- **The queue for heavy commands** gives a chat its whole time from the moment it is told, and a place survives a restart of the chat.
- Warnings between chats are repeated if they were never delivered, and idle chats are no longer woken over files they changed long ago.
- **Shared memory.** "Did not pass", "3 tests fail - see log" and "not checked: no Mac" are read as open, lasting facts stay, and the fill of the context is right straight after compaction.
- **Notes.** A note on a drive without a recycle bin is not deleted. One large file no longer hides the others, unreadable folders are reported, headings like `C#` are found, names with a colon work on macOS and Linux, and a slow proposal no longer replaces the one you opened.
- A chat can start in a new repository that has no commit yet.

## [0.8.10] - 2026-12-31

- Nova's code is tidier inside: the two largest files are split into one file per card, menu and job, and repeated helpers are merged. Nothing looks or works differently.

## [0.8.9] - 2026-12-31

**New**

- **Ask another model with `@`.** Start a message with a model's name, such as `@opus` or `@astra`, and it answers in its own chat beside this one, with the conversation so far. Several names at once, such as `@opus @astra which of these is right?`, each get a chat. In **Settings > Behaviour > Keywords for models** you can write your own, such as `g = gemini-4-hydrogen xhigh`, so that `@g` calls that model at that effort.
- **Second opinion.** A row in a chat's ⋯ menu has another model read the changes the chat made and say what it would question; its answer comes back into the chat. **Second opinion after changes** in Settings > Behaviour, off by default, asks for one each time a turn changed files.
- **Pin a message** to the top of its chat with the pin that shows when you rest on it. A click on a pinned line goes to the message. Pins stay after a restart.
- **Project budgets.** A project's Settings tab has a daily and a monthly budget in dollars. Once the chats in its folder reach it, they take no more messages until the next day or month. Spend is estimated at API prices.
- **Save a replay** in a chat's ⋯ menu draws the session in Orbit as a 15 second video, with the waiting cut out, and saves it in Downloads.
- **Settings backup.** One file holds your settings, hotkeys, projects, workflow rules and `NOVA.md`, to restore here or on another PC. Logins, keys, environment variables and chats are left out.
- The usage rings' tooltip says when a limit is full at the pace you are going, or that it lasts until the reset.

**Changed**

- Messages that Nova, a subagent, another chat or a background task wrote no longer look like yours. Each is a row like a tool call, on the same connecting line, that says who it is from, folds with the thinking and tool rows around it, and opens on a click. (#449)
- Drop a folder in the session list on the middle of another one to put all its chats there; the dropped folder leaves the list. Dropping it between two folders still changes the order. No files move, and **Take out** in the folder's right-click menu undoes it. (#452)

**Fixed**

- Starting Nova with the PC is lighter on it: reading your history gives way to the window and to other programs. (#451)
- The freeze of a few seconds after Resume was fixed in 0.8.7; on a made-up history of 1.1 GB the window now stands still for 0.1 seconds at most. (#451)

## [0.8.8] - 2026-12-31

- **Nova for Windows is now code signed.** The installer and `nova.exe` carry a timestamped signature from Microsoft Artifact Signing, so Windows can show who published them and that nobody changed them.

## [0.8.7] - 2026-12-31

- Fixed: Nova could stand still for many seconds after it started when Claude keeps the same chats in two project folders, for example after you renamed or linked one. It read those chats a second time from their start, which could also show their messages twice. With 222 such chats the window stood still for 5.5 seconds and now for 0.04. An idle window with such chats also uses less than half the processor time.
- A chat that runs outside Nova goes on in the list when its project folder is renamed, moved or linked while Nova is open. Before, its new messages could be missing.
- Looking for the file of an old or a new chat, and handing off a long chat that Nova has not read yet, no longer hold up the window.
- When the window stands still for 0.4 seconds or longer, Nova's log says for how long and in which step. It holds nothing from your chats.

## [0.8.6] - 2026-12-31

**Specializations**

- **All seven specialization texts are rewritten and measured** against the same agent without one. On projects they were never tuned on, with Sonnet 5.6, Bug hunt found 78 real bugs instead of 8.5, Review 87 real problems instead of 13 and Security review 34 instead of 9. On open source apps picked afterwards the three found 3 to 5 times as much.
- Ideas only missed none of 24 points that matter, instead of 10. Ship failed none of 30 release checks after "wrap it up", instead of 20, on a project an earlier text had failed on. UI review left 2.5 faults in a new app instead of 7. Performance made programs 1.5 to 2 times faster than the plain agent did.
- They cost more: 2 to 6 times the plain agent. On Opus 5.6 UI review and Ideas only gain less, and some projects show no gain. [Every result, also those without a gain](docs/specializations/README.md).

**Learn from mistakes**

- **Nova now learns from what you say in passing.** Before, it noticed only orders such as "never do that". Now Claude Haiku reads each follow-up of four words or more, with the end of what the agent had said before it, so "customers get dates written out" becomes a lesson too. In tests on a project it was never tuned on, agents repeated 14% of the mistakes they had been corrected on, against 87% before. [Results](docs/specializations/lessons.md).
- This sends more of your messages to Claude Haiku than before, still only while **Learn from mistakes** is on (off by default) and at most 40 times a day.
- A command that fails and then works another way counts, also when a pipe hid the failure. One that an edit fixed does not.

**Fixed**

- Switching a kind of notification off also takes back the ones already sent. Windows shows a burst one after another, so chats that a script started kept popping up after **Notifications from agents you did not start** was off.
- Security: pictures and previews no longer open files on another computer's network share by themselves, and shared memory never writes through a link.

## [0.8.5] - 2026-12-29

- **Open Chrome when a chat needs it.** A new switch in **Settings > New agents**, off by default: when a chat uses Claude in Chrome and no browser is connected, Nova opens Chrome. Several calls or chats at once open it once. The Claude extension must be on in the Chrome profile that opens.

**Freezes**

- **Resume** after Nova closed unexpectedly no longer freezes the window while it reads the chats. With 12 long chats it stood still for 3.4 seconds. The chats now start one after another while you go on working.
- Sending a message to a long chat from an earlier run, opening it from a notification, and going back to an earlier message in it no longer freeze the window. Nova reads the chat in the background, and your message waits in its queue until then.
- **Make coordinator** and every other restart of a chat no longer wait for the old agent to end.
- A coordinator that writes to old chats, scheduled prompts and goals no longer freeze the window while a long chat is read.
- Settings, the chat list and running chats are saved in the background, so a busy disk no longer holds up the window.
- Opening a link or Chrome no longer holds up the window while the browser starts.
- The session list is sorted into folders faster, which took a moment each time a chat started when you have thousands of them.

**Fixed**

- Quitting Nova no longer closes a browser or image viewer that Nova had to start (Windows).
- A chat you delete while **Resume** is offered or still starting chats is no longer started again.

## [0.8.4] - 2026-12-28

- **Nova uses much less of the computer.** Measured with 3,900 chats: a window where no agent works takes about a third of the processor time it took, and about 20 MB of memory of its own, was 30 to 50. While an agent works it takes about two thirds. Starting costs a quarter of the processor time, and all chats are listed in about 12 seconds. The first start after an update reads every chat once and takes longer. The space view with thousands of strands costs about half.
- Folders in the session list can **Move to top** and **Move to bottom** from their right-click menu.
- The session list opens with the same folders and subagents folded and unfolded as when you closed Nova.
- In the row of mode and specialization icons, what is on changes only its icon's colour, with no fill behind it. The coordinator icon is blue too when the chat is a coordinator.
- Fixed: **Resume** after Nova closed unexpectedly started the chats again but left their agents idle. The agents now carry on where they stopped, after an update too.
- The privacy page now says which parts of Claude's transcripts Nova keeps on this PC for its list and search.

## [0.8.3] - 2026-12-27

- **Idle chats give their memory back.** A chat that has done nothing for 5 minutes has its agent closed, along with the MCP servers it started. The chat stays where it is, and your next message brings it back. Change the time in **Settings > New agents > End idle chats after**; 0 is never. A chat stays open while it works, waits for you or has something running, and when you turned Remote control on for it by hand.
- **A CPU limit for agents.** **Settings > New agents > CPU limit for agents** (Windows) caps what all agents and the builds they start use together, as a percent of the computer. Off by default.
- **A mode can be turned off for the open chat.** Click the lit mode again and the chat stops using it, not only new agents. Before, this worked for ultracode alone.
- The mode and specialization that are on are lit in blue, in the row of icons as well as on the bar.
- Fixed: Stop did nothing while a chat was still starting Claude Code. It now ends the start at once and puts your message back in the message box.

## [0.8.2] - 2026-12-27

Many fixes for problems that new users would meet first.

**Starting**

- Nova starts on a PC without the Visual C++ runtime. Before, a fresh Windows could show a missing DLL message instead of Nova.
- A Claude Code that was installed with npm is found.
- On a PC without a usable DirectX 12 driver Nova tries the other graphics systems, and if none works it says so instead of closing without a word.
- Starting Nova twice quickly opens one Nova, not two.

**Freezes and crashes**

- **Nova no longer freezes when agents write a lot at once.** With many chats, the window, the tray icon and its menu could stay stuck for minutes.
- When the graphics driver restarts, Nova goes on drawing. Before, the window stayed frozen until you restarted Nova.
- A large paste and a file with one very long line no longer hang the window, and removing a worktree runs in the background.
- Fixed crashes from the arrow keys in very small windows, from Vim's visual mode after deleting the marked text, and from deeply nested maths in a reply.

**Your work is kept**

- Quitting asks first when a file in the editor has unsaved changes, and messages that wait in a chat's queue are there again after a restart.
- A damaged settings, rules or cards file is kept as a `.bad` copy next to it and Nova tells you. Before, Nova started with the defaults and saved them over your file, permission rules included. Settings are now saved in one step, so a crash or a full disk leaves the old file.
- Long drafts are kept (up to 4 MB, was 100 KB), text replaced through an input method can be undone, and a half-written message to a subagent is still there when you come back to it.
- Saving a file with mixed line endings keeps the kind most of its lines have.
- After two crashes in a row, Nova still offers to resume the chats that ran.

**Agents**

- When an agent asks for two permissions at once, you get both. Before, the first request was lost and the chat waited for ever.
- When Claude Code stops with an error, the chat shows what it said.
- Permission rules read `$'...'` strings, curly quotes and unusual line breaks the way the shells do, so a denied command cannot hide behind them.
- Stopping a chat of another provider ends its helper processes too, also while it is still starting.
- Auto-fix, auto-merge and waiting restarts go on while Nova is in the tray.
- Daily schedules keep their time of day when the clocks or the time zone change.
- A saved SSH password answers only the question it was typed for, not a request for a one-time code.
- `Enter` and `Delete` in the session search act on the chat you picked, also when the list moves at that moment.
- A chat is no longer shown as open in another program after Windows gives that program's number to something else.
- Sharing an MCP server with another CLI never replaces a settings file Nova cannot read.

**Updates**

- Nova looks for updates every 6 hours, not only at start. A slow download is no longer cut off after 10 minutes, and an installer that cannot start is not tried again and again.

## [0.8.1] - 2026-12-26

- **Lessons can be accepted by themselves.** Turn on **Settings > Behaviour > Accept lessons without asking** (off by default) and Nova uses new lessons at once and tells you. Remove any of them in the **Lessons** tab. Lessons that already wait stay for you to decide.
- **A finished task is cleared up when a chat starts the next one.** With shared memory on, an agent that sets a new goal is asked to strike what only the last task needed and to keep what later sessions need in your long-term notes. Before, this happened only when a `/goal` was met or a coordinator finished a thread.

## [0.8.0] - 2026-12-26

- **Agents learn from their mistakes and from you.** Turn on **Settings > Behaviour > Learn from mistakes** (off by default) and Nova notices when you correct an agent, undo its changes, go back to an earlier message or deny something, and when a command, a check or CI fails and then gets fixed. Claude Haiku reads only those moments and turns them into at most two short lessons (#439).
- **You decide what is kept.** Lessons wait in the new **Lessons** tab of the Code card: accept, edit or skip each one. What you ask for outright is proposed at once; a lesson Nova works out by itself needs the same mistake in two chats.
- **Later chats are told what fits**, on every provider: a project's lessons with the first message, others when the words or files match. A lesson can also become a permission rule, a line in `NOVA.md` or a skill.
- **Lessons that do not work get stronger.** Nova counts how often a mistake comes back after its lesson and then proposes a clearer or stricter one. A lesson no chat needed for 100 chats is retired.

## [0.7.6] - 2026-12-26

- **Vault has a bottom bar of its own.** Vault is for reading notes, not for starting agents, so the project, model, effort and mode buttons make way for **Folder**, **Tag**, **Date** and **All notes, New, Important** dropdowns. Hiding folders is in the Folder dropdown.
- **Search in Vault opens like the pencil in Console.** Click the search icon, press `Ctrl+F` or just type, and the bar becomes the search field. Click anywhere else and it folds away with your words kept; `Esc` clears them. The search card at the top is gone, so the stars have the whole window.
- The notes folder you picked in Vault is there again after a restart, and the hotkeys for model, effort, mode and folder rest in Vault while no chat is open.
- When no note matches your search and filters, Vault says so and offers to show every note.

## [0.7.5] - 2026-12-26

- **Vault, a third layout next to Orbit and Console: your long-term notes as stars.** Every note in your notes folder is a star, grouped by folder or project, with lines between groups whose notes link to each other. Pinned notes and notes many others link to are bigger and brighter, new and recently edited ones are orange, and a star blinks while you or an agent reads or changes its note. Stars keep their place between restarts. Choose it in **Settings > Visual** or press `Alt+Shift+O` (#433).
- **Fly to any note.** Start typing to search by word and by meaning: matches light up, the rest dims, `Enter` flies to the best one and `Enter` again opens it. Rest the pointer on a star for its name, zoom in to see the names of all stars around you, and click one to read it (#433).
- **Show only what you want**: filter by folder, tag, date, new and important, or hide folders such as photos. Filters, hidden folders and the search stay after a restart (#433).

## [0.7.4] - 2026-12-26

- **Past chats load faster at start, with less CPU.** Nova skips the parts of Claude's transcripts it never shows, such as API request logs and hook output, and reads the pictures in a chat only when you open it.
- **Less CPU with thousands of chats listed.** The session list is grouped and sorted with less work on every frame.
- **Less disk use.** Pictures from chats you never open are no longer copied to Nova's folder.

## [0.7.3] - 2026-12-25

- **Other apps on this computer can show and answer your chats**, such as Luma's taskbar: which chats run, which one waits, how much of each plan is used, and Allow, Deny or an answer without opening Nova. Off by default, in **Settings > General > Let other local apps show and answer chats** (#432).
- **Text no longer shifts while a number counts** to a value of the same length, such as the line under a chat: digits after a sign like `+` or `$` now all have one width.
- **A shorter line under each chat.** The cost estimate shows when you rest the cursor on the tokens, and the time left on the time of the last message, together with the total time spent (#430).
- **Nova no longer waits for Windows Explorer when a taskbar starts.** A restart of Explorer or of Luma's taskbar could leave the window not responding while Explorer was busy.

## [0.7.2] - 2026-12-25

- **Much less CPU while an agent works.** The shimmer and the moving dots are redrawn on their own, at the same frame rate, instead of laying out every open chat 60 times a second, or 240 after a key or mouse move.
- **Long chats lay out faster**, and typing, scrolling and streaming redraw with less work.
- **Less memory with long chats open.** Text far from the part you see is let go after 20 seconds and prepared again when you scroll back.
- **A window hidden behind others** no longer draws animations.
- **A preview out of sight for 15 minutes is closed**, which frees the memory of its browser, and loads again when you or the agent return to it. A page with something typed in it stays open.

## [0.7.1] - 2026-12-25

- **Notices moved** from the line above the action bar to a small card at the top right, with Undo or Resume as buttons. Up to three stack up with the newest in front, and fan out into a list while the pointer is on them (#284).
- **New confirmation screens.** Quit and update ask in one small card that says how many agents stop. A permission request is a card with the command in a code box and **Deny**, **Always allow** and **Allow** as words with their keys. The first-start layout choice matches them (#337).
- **A chat's header shows its mode and specialization** as icons left of the title (#427).
- **The line that says what an agent is doing** shimmers while it works, and slides from one step to the next.

## [0.7.0] - 2026-12-24

- **Agents that work as a team.** Every thread a coordinator starts, on any provider, ends with a result form: commit, tests, faults, what was not checked and what needs you. Nova checks that the commit exists and keeps the form through compaction and restarts. Agents are told to skip a test that already passed on the same commit and system, except before a release (#422).
- **Build, check, fix by itself.** When a coordinator has a thread checked, Nova passes the faults to the builder and the fix back to the checker, for up to two rounds, and always checks the last fix. The coordinator gets one line per round and the final result, and decides when faults are left. A builder whose chat is long or compacted hands the fix to a fresh chat (#422).
- **One task list per project**, on the Threads tab of a project: what is ready, what waits for what, and which thread took it (#422).
- **Long-term notes.** Choose any folder of Markdown files, such as an Obsidian vault, in Settings > Behaviour, or one per project. Search and read the notes in **Code > Notes**, and agents can too. When work ends, agents propose notes to keep, and you accept, edit or skip each one. A switch, off by default, lets them add and update by themselves; removing a note always asks. A small download lets this search and the agents' shared memory search match by meaning, on this PC (#422).
- **Shared memory shows what fits.** Agents on every provider get only the entries that match their files, issue and words, plus blockers and failed attempts. Entries can name their evidence, are replaced only when an agent confirms it, and expire once their version ships. Your own entries are never retired by an agent, and entries written at the same moment are no longer lost. The Context tab shows how often entries are used (#422).
- **Worktrees for every provider.** A chat started in a worktree gets its own folder and branch with any provider, not only Claude (#422).
- **Threads that fit together.** A coordinator can join its threads into one combined branch and run the tests there; your checkout, main and remotes stay untouched. Two threads that change the same function are told once (#422).
- **Heavy commands wait in line** across all chats and windows on this PC, by agreement. Settings > New agents sets how many run at once, and Background tasks shows the line (#422).
- **Auto-merge waits for the coordinator's OK** on that exact commit while threads or checks are still open, and the coordinator hears when the checks pass (#422).
- **Clean up** in **Code > Worktrees** removes the worktrees, branches and build folders of finished threads, after Nova checks that everything is merged and committed (#422).
- **Model suggestions.** Coordinators see which model fits an easy, medium or hard task and what is left of each plan. Nova never switches by itself (#422).
- **Numbers count to their new value** when they change: usage, context, tokens, cost, tool and file counts, badges, Dashboard, Usage history, System and Settings. **Reduce motion** shows them at once (#425).

## [0.6.16] - 2026-12-24

- **Review pull requests in Nova.** Open one from Source control, the Dashboard or a chat's menu: read the diff, comment on lines, mark files as viewed, and send it all as one review with Comment, Approve or Request changes. Drafts stay on this PC until you send them. **Review with an agent** starts a chat that looks for faults and posts nothing. Needs the GitHub CLI (#408).
- **New issue** in Source control, the palette or with `/issue TITLE` writes a GitHub issue: repository, template, title, description, labels, assignees and milestone. The draft survives a restart (#409).
- **Privacy mode** (Settings > General, `Alt+Shift+P`) shows stand-ins such as "Chat 3" for chat titles, projects, folders, accounts, servers and branches, and stars out email addresses, keys and passwords. **When sharing**, the default on Windows, does it while Nova sees a screen share; **Always** and **Off** are the other choices. Nova cannot see every sharing program, such as the Discord app: use **Always** there (#415).
- A long notice wraps in a small window, and a long folder name ends in "…".

## [0.6.15] - 2026-12-24

- **Goals.** `/goal all tests pass and the page loads in under 1 second` tells an agent what "done" means. It then checks its own work after each turn and keeps going until the condition is met, with evidence, or it needs you. A row in the chat shows the state and lets you edit, pause, go on or end the goal, and the progress timeline shows its rounds. A goal pauses by itself when you stop it, on an error or a usage limit, when no progress is made, after 25 rounds, and when Nova restarts (#410, #418).
- **Mark up a page** (`Alt+A`, Windows). In a chat's preview, click any part of the page and type a note, such as "make this smaller". Notes stay as numbered pins on the page and as chips in the message box until you send them. The agent gets each note with the exact element, its styles and, where possible, a picture (#417).
- **Design system.** Settings > Behaviour takes the fonts, colours, spacing, components and motion you like, and agents use them when they design something. Each project has a **Design** tab (**Code** > Projects) with values of its own, a design file agents should read, and an off switch (#401).
- Fixed: a message to a chat that was working in another program was dropped, and a coordinator was told it had been sent. The sender is now told, and what you typed stays in the box.

## [0.6.14] - 2026-12-24

- **Quote part of a reply.** Select text in an agent's message and press **Reply**, right-click it or press `Alt+Q`: the quote sits above your next message as a chip and goes out with it. A selection can now run across paragraphs, code, tables and several messages (#414).
- **Scheduled prompts that continue a chat.** `/schedule every 30m PROMPT` in a chat now continues that chat, with its context, model and folder; `/schedule new` starts a new chat each time, as before. A menu on each row in Scheduled prompts changes it, or keeps one chat for all runs. A run that could not start stays listed with the reason and **Try again** (#407).
- **Cost estimate.** A new switch in Settings > Behaviour, off by default, shows what a Claude or Codex chat would cost at API prices, right of its token count. A model whose price Nova does not know shows no number (#416).
- **Expand thoughts, tool calls and hook notes.** A new switch in Settings > Behaviour, on by default. Off folds everything between two messages into one row; questions, permission requests and errors stay in sight (#404).
- **Settings > Accounts** shows every login's plan in the same box on the right, for all providers, and the rows that add a login end in an orange plus button (#403).
- The idle CPU and memory targets of the quality rules take decimal numbers, such as 0.3 (#402).
- Messages waiting for a chat now also go out while Nova is hidden in the tray.
- Fixed: the window froze for a moment when several chats started at once, such as a coordinator's threads.
- Fixed: when a chat could not start, what you had typed for it could be lost. The chat now stays in the list with your text in its box, and Enter starts it again.
- Fixed: **Retry last message** could send a message that had already been answered.
- Fixed: a message Nova could not send goes back to the message box, above what you typed since, and no longer replaces it.
- Fixed: **Edit and resend**, rename and export could wait until something else happened in Nova.
- Fixed: a coordinator that had changed folder with `cd` could not start threads in a worktree. `start_chat` now uses the chat's own folder.

## [0.6.13] - 2026-12-24

- **Shared memory for a whole project.** With shared memory on, all chats of a project now share facts, failed attempts and blockers, so one chat's warning reaches the next. Goals and decisions stay with each task. A new goal strikes the agents' older ones, never yours.
- Fixed: with **Continue on another login when one runs out** on, a chat could move from a login Nova knew nothing about to one that pays per use, or to a login that was not signed in. It now moves only to a login it knows to be signed in, and to a pay-per-use one only from another (#377).
- Fixed: a chat that moved to another login could lose the end of a long request, or a message that began like one of Nova's own. Moving twice no longer nests the earlier hand-off (#377).
- Fixed: one usage limit could move a chat twice, or move a chat you had just stopped (#377).
- Fixed: a chat opened again could carry on under another login than its own. A default login whose file cannot be read for a moment is kept, and one that is gone falls back to the main login with a message (#377).
- Fixed: a login could get a name Windows reserves, a new login could take over the folder of a removed one, and a double click removed a login (#377).
- Fixed: a long shared memory showed new agents only goals and decisions, and never the rest. Blockers and failed attempts now come first, every kind gets a share, and what does not fit follows with your next messages.

## [0.6.12] - 2026-12-24

- **Several logins for one provider.** Settings > Accounts takes more than one login for Codex, Gemini, Qwen, Copilot, Grok and opencode; choose one per chat or as the default. A new switch in Settings > Providers, off by default, carries a chat on with your next login when one reaches its usage limit, and never moves to a pay-per-use one by itself. Kiro and Antigravity allow only one login (#377).
- **Three card groups instead of four.** Setup is gone. Library also has Permission rules and Claude Code settings; Manage has Usage history, System, Installation and Devices; Code has Cloud session and Import sessions. Lines set the header and the tab list apart, and every card has a close button beside its pin and chevron (#385).
- **Today** in Usage history, left of 7 days, shows your tokens by the hour. A session now counts in every range it was used in, not only the one it began in (#390).
- **Detailed System card.** A new switch, off by default, adds clock speeds, temperatures, power, load per thread, and disk and network speed, with more when you rest the pointer on a ring. Nova shows only what your computer gives without administrator rights (#392).
- **Dashboard.** System shows its four rings side by side, and **Edit** offers new sections: CLI updates (on), recent artifacts, pull requests and issues, and worktrees (#393).
- **Settings.** New agents is split in two: how agents start stays there, and how chats act is in **Behaviour**. Voice has its own section. The build standards are now called quality rules, with plainer words (#394, #397, #398).
- **`Ctrl+W`** closes the card in focus and **`Ctrl+Shift+W`** closes every open card. Both can be changed in Settings > Hotkeys (#395).
- **New coordinator** opens the prompt with its own greeting and "New coordinator of" your project, and starts with your first message, instead of looking like a chat that already runs (#399).
- Fixed: in a narrow Console window, a chat beside the Dashboard was squeezed to a strip. The session list now steps aside until there is room (or closes the side card when you ask for the list).
- Fixed: opening a card changed the mode icon on the bar (#391).
- Fixed: handing off a chat that had worked in another project's worktree started the new chat there, under another folder in the session list. It now starts in the chat's own folder (#396).

## [0.6.11] - 2026-12-23

- **Code card.** The `☰` menu has a **Code** group with Projects, Workflows and Memory, and two new tabs. **Source control** lists the pull requests and issues your agents worked on, sorted by time, project or number. **Worktrees** lists the extra git worktrees of your projects, with their branch, changes and chat, and opens or removes them (#382).
- **About Nova.** The last row of the `☰` menu shows your version and system, with a button that copies both, and links to the source, releases, privacy page and licence (#383).
- **Report a bug.** In the `☰` menu, or `/bug TITLE`: Nova shows your versions, a few settings and the end of its log, with paths, names, chat text, emails and keys taken out. **Open issue** copies that text and opens a new issue on GitHub (#384).
- Fixed: a new-chat pane too narrow for its greeting showed none. The greeting is now set smaller there (#373).

## [0.6.10] - 2026-12-23

- **System** in the bar's `☰` menu shows how busy your computer is: rings for the processor, memory, disk and graphics, and below them what each chat, or each project, is using. Nova measures only while that card or the dashboard's System section is open (#378).
- **Up to three cards on the right in Console.** Dashboard, Usage history, System and Release notes stand one above the other instead of replacing each other. Drag the gap between them to share out the height; the open cards and their heights come back at the next start (#379).
- **Dashboard.** A card in the `☰` menu with the most important lines of the others: plan limits and today's tokens, agents that need you, background tasks, scheduled prompts, working agents, how busy the computer is and what this version changed. Click a line to open it; **Edit** picks the sections and their order (#380).
- **Active work.** Chats that are running, or waiting on you mid-turn, sit in their own group at the top of the session list, with their folder's name beside them. They go back under their folder a few seconds after they stop (#381).

## [0.6.9] - 2026-12-23

- **Build standards** (Settings > New agents). One switch tells agents on every provider to keep spacing even, check every state, lose nothing you typed and do no work while idle whenever they build an app or page, without you asking. Each group of rules has its own switch and can be edited, and you can set an idle CPU and a memory target.
- **Specializations.** A new button beside the mode button gives a chat one job on top of any mode: UI review, Bug hunt, Performance, Review, Security review, Ideas only or Ship. Change it at any point in a chat, on any provider; it applies from your next message. Make coordinator is there too.
- **Coordinators build in Eco mode with the build standards** by default. In tests that cost less than a plain chat and left fewer faults. They also give each thread a specialization that fits, and have another thread check changes you can see before they call them done. A mode you have on still wins, and Settings > New agents turns it off.
- A chat's ⋯ menu is shorter: Preview (the globe beside it), Review, Security review and Make coordinator left it. Preview keeps `Ctrl+6`, the other three are in the specialization menu and on a right click of the chat's row, and all four are in `Ctrl+K`.
- An empty new-chat pane in Console has its message box and microphone in the pane instead of the bar, and the greeting over a new chat changes from one to the next (#373).
- **Archive a folder.** Rest on a folder in the session list and click **Archive**, or right-click it: the folder, everything under it and its strands are hidden. The eye button shows them again with **Unarchive**, and a new chat there brings the whole folder back (#374).
- **Voice settings** (Windows). Settings > General > **Voice** picks the microphone, the voice that reads replies aloud, its speed and volume, and how long a pause ends a phrase, with a button to try the voice (#375).
- **Devices**, a new tab of the Setup card, lists this computer, your SSH and WSL machines, phones and tablets, and simulators and emulators, and says which are on. Click one for its system, processor, memory, free disk, graphics, battery and Claude version. Nova never asks for a password there, and a stopped WSL distro stays stopped until you click **Check** (#376).

## [0.6.8] - 2026-12-23

- Fixed: **Make coordinator** froze the app on a chat with a long history. Nova now reads the chat in the background, says so, and makes it the coordinator when that is done (#370).
- Fixed: the copy button flickered over a message that appears more than once in a chat, such as "Hook changed" (#371).

## [0.6.7] - 2026-12-23

- **Images and video.** The model list has an **Images and video** group: pick one, describe what you want, and the picture or clip shows in the chat; the next message changes the last picture. It uses your own plans (Codex, Grok, Antigravity) with no API key, or your own computer through ComfyUI or any server with `/v1/images/generations`. Agents get `make_image` and `make_video`, which ask first, and pictures Codex makes in its chats show there too (#332).
- **Interactive pages from MCP servers** (Windows, Claude chats). A tool that comes with a page, such as a form, a chart or a map, shows it under its tool call, and you can use it there. The page runs in a sandbox: it reaches only the sites its server declares, and every tool it calls goes through the chat's permission mode (#333).
- **iOS Simulator** (macOS with Xcode). Apple's virtual iPhone in a pane beside the chat: pick a device, start it, and click or drag on its screen to tap and swipe. Agents can install the app they built, open it, tap through it and see the result. Tapping needs the free AXe tool, and Nova shows the command. Tested only on GitHub's Mac, not by hand (#334).
- **Back, forward and reopen in Console.** `Ctrl+←` and `Ctrl+→` go through the chats you had open, and `Ctrl+Shift+T` reopens the one you closed last. Each has a button at the top left, beside the session list button, and you can change the keys in Settings (#368).
- Long prompts of yours show their first 8 lines, with **Show more** for the rest (#369).

## [0.6.6] - 2026-12-23

- The preview opens beside the messages instead of over them. Drag the divider to share the room; `Ctrl+6` or the globe opens and closes it (#354).
- Web links in a chat open in Nova's preview. `Ctrl`+click opens your browser, and claude.ai and sign-in pages always open there. A setting turns this off (#359).
- The preview has tabs, and the agent works in its own. Nova asks before an agent reads a new website, and before it clicks or types there. You can share your tab for reading (#356).
- A draft an agent writes for you shows as a card you can edit, copy, or insert into the text box you last clicked in the preview. It is never sent for you (#357).
- When an agent uses Claude in Chrome, a Chrome view opens beside the messages with the site, the current action, the latest screenshot and a Stop button. Click the picture to bring Chrome to the front (#355).
- Dispatch from phone can cover all your projects: Settings > New agents > **Dispatch into** > All projects, for up to 8 folders (#360).
- See your Claude and Codex plan under Setup > Installation. **Change plan** opens the plan page in your browser, also from Settings > Accounts (#364).
- Hover the number of tools in a chat's stats line for a count of each tool. The context figure no longer says "ctx".
- Eco mode proves a change with the one check command your task or project names, and invents no others. In tests that made it about 5% cheaper than before when a command was named, and the same otherwise ([results](docs/modes/eco-rules.md)).
- Lower use while nothing happens: Nova looks for new sessions less often, draws less in Orbit, and gives memory back when it is in the tray.
- Fixed: long chats and the session list got slow with many saved sessions, and Nova froze for up to 3 seconds when it met a long chat from a terminal (#363).
- Fixed: opening the Library, searching it and changing its tabs could freeze the app while it looked at every document your agents made.
- Fixed: switching between Orbit and Console closed panes you had clicked away from, and unpinned some. They come back as they were.
- Fixed: a new chat dropped on the Console panes could move to another place after its first message. It keeps its place.
- Fixed: hover cards and tooltips stayed for a second or two after the pointer left. They hide at once.
- Dictated words show about a second sooner, and the first words after you click the microphone are no longer lost.
- Fixed: Nova crashed when you closed a chat or clicked away while it was still writing down your words.
- Fixed: the dictation button was gone, or sat too high in the bar, while a message box held a draft.
- Fixed: more folders of removed worktrees are listed under their repository.

## [0.6.5] - 2026-12-22

- Make a Claude chat you already have its project's coordinator: from its ⋯ menu, a right click in the session list, or `Ctrl+K`. It keeps its messages and takes over the threads of an earlier coordinator (#346).
- Running a command block opens a small terminal under it, with live output, typing, stop, run again, and a button to move it to the Terminal tab (#351).
- Drag the **+** of a folder in the session list onto the Console panes to place a new chat where you want it (#350).
- The Library has a search box for everything in it, or for only the open tab (#353).
- Every Library list can be sorted: by name, newest, type, status, or the ones that are on first. Plugins turn on and off with a switch, as in Settings.
- Fixed: for half a minute after a start, dropping a chat on the Console panes could fail with "Split view holds 3 columns" because of saved chats that had not come back.
- Fixed: messages sent from your phone could show below the replies, thinking and tool calls that answered them. Each reply sits under its own message.

## [0.6.4] - 2026-12-22

- Every message box has an orange send button. It does what Enter does and is dim while there is nothing to send (#345).
- The Sessions list shows only folders you use. A folder an agent made for tests or temporary work sits folded under the session that made it, or under one **Temporary folders** group when that session is not known. Build folders and removed worktrees are listed under their repository (#348).
- When an agent cannot reach Chrome, the chat says why and what to check, and its ⋯ menu has **Connect Chrome**, which opens the extension's page in Chrome (#358).
- Fixed: hiding the session list, opening, closing and resizing cards, and dragging them could freeze for up to half a second in Console with long chats open. Nova wraps the messages in view first and the rest in spare moments (#342).
- Fixed: a chat moved to another folder in the Sessions list when its agent started working in a git worktree. It stays under its project folder (#348).
- Fixed: a handed-off chat landed in a new folder. It stays beside the chat it came from and keeps working in the same place (#349).
- Fixed: after a usage limit, the buttons ran out of a narrow chat. They wrap onto more lines (#347).
- Fixed: hover information showed only for the chat in use. It shows for whatever is under the pointer, and a strand shows its card while a chat is open (#352).

## [0.6.3] - 2026-12-21

- Move the open chats in Console: drag a pane by its title to an edge of another pane, or to the middle of it to trade places. An outline shows where it will land (#339).
- Fixed: with the session list hidden in Console, the panes left an empty strip on the left. They fill the whole width (#340).
- Fixed: about once a minute the Console session list counted its sessions down and up again. It checks in the background and changes only when it finds something new (#341).
- Fixed: hiding or showing the session list or a side card, dragging a pane and resizing panes stuttered in long chats. Text wraps once for the new width instead of on every frame (#342).

## [0.6.2] - 2026-12-21

- Fixed: in a chat that is not running, the mode icon on the bottom bar had the colour of the model for new agents. It has the colour of the open chat's own model.

## [0.6.1] - 2026-12-21

- **Local models.** Chat with a model on your own computer through Claude Code. Ollama works with no setup; add LM Studio, llama.cpp, vLLM or LiteLLM in Settings > Providers > **Local models** (#304).
- Agents can read, click and fill the page in their chat's Preview tab. Password values are never returned, and frames from other sites are out of reach (#326).
- Click a document in the Library, or its card in a chat, to open it in Nova. claude.ai pages still open in your browser (#331).
- Settings has a **Notifications** section with every notification switch, alert sound and quiet hours, moved out of General (#336).
- Settings > New agents > **Time estimates**, off by default: agents say how much working time they still need, and a coordinator's number includes the chats it started (#325).
- Rewind, undoing a turn's file changes and extra folders work in SSH and WSL chats. Restoring files in a local chat no longer fails with "File rewinding is not enabled" (#329).
- Colours have fixed jobs: orange marks what to act on (caret, focus ring, send, primary button, active tab), blue marks where you are (selected row, pane in use, drop target), and the rest is neutral (#299).
- Even spacing. Gaps, row heights and corners follow one scale in Orbit and Console: titles, tabs, text and the message box share a left edge, turns stand further apart, settings switches sit near their labels, and words fade at the edge of a list that hides more (#300).
- Fixed: chats with other providers were gone after a restart. They are listed again with their whole history, also after a crash, and carry on when you send a message (#328).
- Fixed: the text you were reading moved while the agent wrote. Scrolled up, it stays in place; at the end, the newest message stays in view (#330).
- Fixed: the mode button on the bottom bar showed no mode, or the mode of another chat. It shows the mode the open chat really runs in, also after a hand-off or a restart, and its icon has the colour of the chat's model.

## [0.6.0] - 2026-12-21

- **Light mode for Console.** Settings > Visual > **Theme** is Dark, Light or Follow system, and `Alt+Shift+T` switches between dark and light. Light is a warm off-white across the whole window, code, diffs, the terminal and diagrams included, and it opens as a circle from where you clicked. Orbit stays dark (#320).
- **Zoom in Console.** `Ctrl+=` and `Ctrl+-` make everything larger or smaller from 50% to 200%, `Ctrl+0` goes back to 100%, and Settings > Visual > **Zoom** takes a number. A window too small for the zoom you chose shows as much as fits (#321).
- The More menu is shorter. **Library** (Artifacts, Skills, Plugins, Connectors), **Setup** (Permission rules, Claude Code settings, Installation, Import previous sessions) and **Manage** (Memory, Background tasks, Scheduled prompts, Cloud session, Projects, Workflows) each open as one card with tabs, like Settings. Hotkeys, slash commands, `Ctrl+K` and buttons pinned to the bar open the right tab, and a tab keeps what you typed while you look at another. The new **Artifacts** tab lists the documents your agents made and the pages they published to claude.ai, by chat (#317).
- Remote control can be on by default. Settings > New agents turns it on for every Claude chat Nova starts or resumes, in all folders, only some, or all but some; subfolders and git worktrees count. A chat's own switch still wins. **Dispatch from phone** moved from the More menu to a switch beside it, which shows its state and folder; `Alt+D` and `Ctrl+K` still work (#316).
- The **Compact at 40%** switch shows what Claude Code will really do and where that is set, and a click overrides it without changing Claude Code's files. Codex, Grok, Antigravity, opencode, Copilot, Kiro, Gemini and Qwen follow it too. Claude Code's own default on 1M models is already 400K, so the switch can be on without you having set anything (#319).
- Settings > General has a switch for each kind of notification: permission requests, questions, plans, finished chats, errors, usage alerts, usage limits, Nova updates and the note that Nova is still running. **Notifications** turns them all off at once (#322).
- Searching saved chats is much faster. Matches already in the index show at once, changed chats are read in parallel after them, large tool results are skipped, the index is built in the background after start, and typing a new query stops the old one (#318).
- Provider CLIs update at the same time, each with its own progress, result and error on its own row. Updates that install through npm go one after another and the waiting row says so. **Update all** appears when several updates are out (#323).
- Fixed: an update that changed nothing looked like it worked. Nova reads the version again afterwards and shows "Updated to X", or "Still X after the update" with the last line the CLI printed, until the next try. **Download** says whether it opened a console or a page (#324).
- Fixed: the plan timeline stayed empty on newer Claude models, which Claude Code gives no todo tool by default. Settings > New agents > **Plan timeline**, off by default, turns the tool on and asks new Claude chats to write a plan (#315).
- Fixed: choosing an option in a dropdown, such as Model in a project's Settings, opened the dropdown under it instead.

## [0.5.12] - 2026-12-21

- Dictation writes words again. On many microphones the first moment of sound was near silence, so all later room noise counted as speech and a phrase never ended. Words now type out in the message box while you speak and settle when you pause, and stopping dictation keeps the words still being heard (#302).
- A video an agent names, links or shows with `![](clip.mp4)` appears as a card in the message: a frame from the video with a play mark when ffmpeg is installed, otherwise the file name. A click plays it in the system player (#313).
- A shell code block (`bash`, `sh`, `powershell`, `cmd` and the like, or a plain block that starts with `$ ` or a common command) has a Run button beside Copy. It opens the chat's Terminal tab and types the command there, so it runs in plain sight (#314).
- A chat with a todo list shows it as a progress timeline just above the stats row, in Orbit and Console: a dot for each step (hollow pending, breathing blue in progress, gray done, amber waiting for you, red failed) that stays put while the messages scroll. Hover a dot for the step, click it to jump to where it began, and fold the row away with its small icon. Nova also asks Claude to write a plan in `TodoWrite` for any task of more than two steps (#315).
- Ultracode, a new mode for very large or complex tasks such as audits, migrations across many files, big refactors, research and reviews. The chat plans the work, starts many agents in parallel, has separate agents check their results and merges them, so it uses far more tokens and time; picking it shows a one-line warning. On Claude models it turns on Claude Code's own ultracode for the whole chat. On other providers Nova runs it with its chat tools and shared memory: the agents it starts branch off the chat's strand in their model's colour, and the chat's Workflow view shows the phases (plan, fan out, verify, merge) with each agent's state. An ultracode chat's card has two violet lights running round it while it works, and the Ultracode icon in the mode menu turns the mode off for the open chat. Settings > New agents has **Run size**, the most agents one run uses at once (10 by default), and **Auto ultracode**, off by default, which starts a large-looking task in ultracode and says so (#303).

## [0.5.11] - 2026-12-21

- A pinned chat stays whole: its strand no longer fades or drops out under **Finished strands fade after** and **Most strands in the scene**, and a chat pinned open when Nova closed opens again next time, however old it is (#308).
- The `@` mentions of a project's pinned files, which Nova puts before the first message of a new chat, are no longer shown in that message (#309).
- The line that folds what happened between two messages reaches past a hook's note, such as "Hook changed `Bash`", so one click hides or shows everything up to the next real message. The note is counted on the line (#310).
- File change rows in the messages show the file name, such as `Write main.rs +12 −3`, instead of its path; the tooltip still has the path (#311).
- A whole table, or any run of its cells, can be selected by dragging across it, and `Ctrl+C` copies the cells as tab-separated rows (#312).

## [0.5.10] - 2026-12-20

- Dictation works with a quiet microphone. Speech no longer had to be loud enough to pass a fixed level, so on many laptop mics nothing was ever written (#302).
- The keyboard focus mark is a thin blue ring just outside the control, with corners that follow the control's shape, instead of an orange line on its edge. The ring around the message box stays inside the card (#269).
- Token counts past a thousand billion read as `T`, and durations past an hour read in hours and days, such as `1h02m` and `1d03h` (#301).
- Console's session list loads past sessions when Nova starts, in either layout, so switching to Console shows them at once. While the first read runs, rows come in as each project is read under a "Loading past sessions…" row. The number beside **Sessions** counts every session in the list and matches its font (#305).
- Folders in the session list can be dragged to reorder them, and the order is kept. Right-click a folder for New chat here, Open the folder, Copy its path, Fold, Move up and Move down. Folder names use the same blue as tool names, the delete confirmation ends in "…" when it does not fit, and the `+` on a folder opens the new chat without the list blinking (#306).
- A message sent with `Enter` while the agent works is held until its turn ends. It shows above the message box with **Edit**, which puts it back in the box to change, and **Send now**. `Ctrl+Enter` sends it at once; such a message has no Rewind or Edit and resend until the agent reads it (#307).

## [0.5.9] - 2026-12-20

- Usage history uses one colour per model everywhere. The ring and the share bars are split into bands in the strand colours of the models behind them, like the bars of the chart (#295).
- What happened between two messages in a chat, such as thinking, tool calls, file changes, pictures and documents, can be hidden and shown with one caret. Everything starts open, and compaction lines always stay visible (#296).
- The Files and Diff views, the changed files list and the line counts of a chat include the files its subagents changed, and for a project's coordinator those of its threads. A fork icon marks them and its tooltip names who changed the file (#294).
- Peek: hold `Space` on a strand to see its chat, scroll to read it, and let go to close it. The key can be changed in Settings > Hotkeys (#297).
- `Ctrl+K` also searches what was said in every chat. Picking a session or a message opens the chat and turns the camera to its strand, at the words you searched for (#298).
- Fixed: in the Diff tab of a file edited more than once, "unmodified lines" opened under its oldest edit, where they could be the wrong lines. They open under its newest edit now.

## [0.5.8] - 2026-12-20

- In Orbit a chat's card has no tab row any more. Its files, diff, terminal, preview and context open from the **⋯** menu, which is now grouped: views first, then Git and reviews, then the rest, with a line between the groups. A row at the top of the view takes you back to the messages. Console keeps its tabs (#293).
- Hovering the `+x −y` line counts under a chat lists the files it changed and how much each one changed; a click on a file opens it at the changed line. A file icon with the number of changed files stands beside the counts and shows the same list (#293).
- The messages show file changes as rows, like the tool calls. Hover a row for its details, or click it to open the file at the line that changed (#293).
- The terminal shows colours: the prompt, the command as you type it, and coloured backgrounds (#293).
- The drop-down menus of the diff list names only; the explanations moved to their tooltips (#293).
- Text typed for a new session is kept when its box closes, until you send it (#289).
- Fixed: a session whose first message starts with an attached file was named by the file's path. It is named by the words of the message now (#290).
- Fixed: when an agent sent a message to another chat that was not running, the card you had open could switch to that chat (#291).
- Fixed: turning the wheel back down in a chat first finished the scroll up. The list now turns at once (#292).

## [0.5.7] - 2026-12-19

- A message sent from the Claude app through Remote control while the chat is working reaches the agent at once. Before, it waited until the agent stopped, so a running task could not be steered from the phone. Claude Code moves the tool that is running to the background, the agent reads the message, and the work carries on (#288).
- When a turn ends with another message already waiting, the chat stays working and no "finished" alert is raised between the two.
- Fixed: a wide table in a message or a Markdown file squeezed every column by the same amount, so a short first column lost half its letters, and cut cells stopped in the middle of a letter. Short columns keep their full width now and a cut cell ends with "…"; hovering it still shows the whole text.

## [0.5.6] - 2026-12-19

- In Console the session list holds every saved session, not only the ones in the scene: **Finished strands fade after** and **Most strands in scene** no longer cut it. A session that left the scene shows how long ago it was last used and opens on a click, and sessions from temporary and scratch folders share one **Temporary folders** group at the end. Nova reads each session's folder and first message once and keeps them while it runs, so the list is not searched again each time it opens (#285).
- In the grouped session list the folder names are frost blue and the sessions are indented under their folder, and the folded subagents row reads **Show N subagents** (#285).
- Fixed: `Esc` in the chat of a working agent stopped the agent. Only the stop key (`Ctrl+.` unless you changed it) and the Stop button stop it now; `Esc` just closes the chat or the message box (#286).
- In Orbit the label at the end of a strand shows the icon of the work mode (Fast, Persistent, Eco or Feather) a chat was started in, between its title and its status (#287).

## [0.5.5] - 2026-12-19

- In Console, dragging a session over a pane shows an empty outline of a card in the place the chat will take, and the open panes slide aside to make room for it. This replaces the grey tint over half of the pane (#281).
- In Console the pane the message box writes to has a frost blue outline, so it is easy to tell which of several panes is in use (#282).
- In Console every chat pane keeps its own stats row (context, tokens, time, pull request and CI) along its bottom edge. Before, only the pane in use showed one, above the bar; the panes now reach down to the bar (#283).
- A subagent's own message box works: open the subagent and type or dictate, and Nova passes the message on through its main agent, as the session list's send button and `@name` already did. In Console typing opens the box and the microphone is there, like for any other chat. A subagent that cannot take messages says why (#280).
- In Console the short notice above the bar sits on its own dark plate, so it stays readable over the panes.

## [0.5.4] - 2026-12-19

- A click on a picture in a chat enlarges it inside Nova, over a dimmed window, instead of opening another app. `Esc` or a click beside it closes it, `Left` and `Right` step through the other pictures of that message, and **Open** still hands it to its own app (#279).
- Pictures a tool sends back to the agent, such as a screenshot or an image file it read, show in a row under the message that asked for them: up to four, or three and a **+N more** tile. Claude chats only (#278).
- Three new switches (#277). Settings > General > **Open a new chat's card when you send it**: off sends the prompt and leaves the chat for you to open. Settings > Visual > **Bend space under the pointer** and **Bend strands under the pointer** turn off the way stars part and strands lean away from the pointer.
- In Console the **+** for a new chat moved from the top of the session list to the right end of each folder row, and starts the chat in that folder.
- Fixed: in Console the bar kept an empty space at its right end while the open chat was a subagent or a cloud session.
- Fixed: in Console the chat pane flickered when one chat replaced another and after a new chat was sent. The old chat now fades out as the new one fades in, on a tile that stays.

## [0.5.3] - 2026-12-18

- Nova has a second layout, **Console**: a flat, warm dark grey window laid out like a desktop chat app, with every feature of the space scene, which is now called **Orbit**. Switch in Settings > Visual > Layout, with `Alt+Shift+O`, or from the `Ctrl+K` palette. The switch is live: cards slide to their new places while the scene fades. A new install is asked which layout to use, with Orbit recommended (#276).
- In Console the session list is a card down the left edge. Chats are grouped by project folder, each folder shows its 5 newest chats and then **Show N more**, subagents fold under their chat, and the rows slide open and shut. `Ctrl+B` hides the list.
- In Console a click on a session opens it as a pane. Drag a session from the list onto the edge of a pane to split the view, up to 3 columns of 2 chats. Drag the gap beside any card to resize it.
- In Console the message box lives in the bar: a pencil icon with the microphone beside it. Click the pencil or just start typing and the bar widens into the message box; a click elsewhere or `Esc` brings the bar back. A new chat gets the whole main area, with the prompt in the middle.
- In Console, Background tasks, Scheduled prompts, Memory, Notes, Usage history, Connectors, Skills and plugins, Permission rules and Workflows open in a column on the right, beside your chats. Settings and the other cards open over a dimmed window. Messages keep to a readable column in a wide pane.
- Usage history shows the By provider and By project shares as a donut with the total in the middle. Hover a slice for its numbers (#275).
- Fixed: many attached images ran past the edge of the card. They now stay in one row inside it that scrolls with the mouse wheel or a sideways swipe.

## [0.5.2] - 2026-12-18

- Skills and plugins has a **Browse** tab. It opens on the most installed public skills on skills.sh, searches them and the plugins in your marketplaces, and installs one with a click. Installing a public skill needs Node.js (#268).
- While a chat works, the last line of Messages says what it is doing and for how long: starting Claude, running your hooks, sending your prompt, waiting for the model, thinking (with a token count), writing, or running a tool. The thinking orb moved to this line, so the wait before the first words is no longer silent (#271, #272).
- A prompt you send stays dimmed and marked "not read yet" until Claude has it, so a prompt sent while Claude is busy no longer looks read at once (#274).
- Fixed: a long tool name stayed cut off after you opened its row. An opened row now shows the whole name on lines of its own (#270).
- Fixed: Nova froze for about 20 seconds when a chat started in a folder on a WSL distro that was not running (a `\\wsl.localhost\...` folder). Nova now starts the distro in the background, says so, and goes ahead once it is up (#273).

## [0.5.1] - 2026-12-18

- Nova uses less of your graphics chip: with up to 50 strands and agents working it fell from about 12% to 9% of an integrated GPU, and with 1,000 strands from 22% to 19%. The picture is unchanged.
- Task Manager shows about 10 MB of memory for Nova instead of about 135 MB. On Windows, Nova now hands memory it no longer reads back to the system shortly after it starts, is resized, loses focus or hides to the tray. The memory it has reserved is the same as before.
- Nova starts with a lower memory peak: it no longer rebuilds its drawing surfaces when the window is shown at the size it already has.

## [0.5.0] - 2026-12-17

- Computer use on Windows: turn on Settings > New agents > **Computer use** and new chats on any provider can see your main screen and click, drag, scroll, type and press keys in your apps. It is off by default, and each kind of action asks first unless the chat's permission mode skips asking (#257).
- Press Esc twice in any app to stop every chat that is using your computer. Switching Computer use off stops them too, and Nova's own window is off limits to them.
- Permission rules have a Computer category: `Computer(click)` covers one kind of action and `Computer(app:chrome)` one app, so you can deny the apps an agent must never touch.
- Dictation and voice chat turn what you say into text about four times sooner: a short phrase now takes about a quarter of a second instead of about a second.

## [0.4.17] - 2026-12-17

- Claude can publish pages to claude.ai from a chat: turn on Settings > New agents > **Claude Artifacts**. Claude asks before it publishes, and pages start private to you. It is off by default because the tools add about 13K tokens to each chat (#266).
- A page or a Claude Doc that a chat publishes or edits gets a card under the message and in the Files tab, with a button that opens it in your browser (#266).
- A project's pinned files open inside the Projects card, with the same preview, editor and save as the Instructions tab (#265).
- Settings > General has two new switches, both on by default: **Notifications from subagents**, and **Notifications from agents you did not start**, which covers `claude -p` runs by scripts, tests and other agents, and chats that another chat started.
- Fixed: a chat's "% ctx" could jump when you clicked its ring, for example from 25% to 62%. Nova now asks Claude Code for the chat's real limit at the start and end of every turn, so the number, the ring and the popup agree.

## [0.4.16] - 2026-12-17

- Nova uses less of your computer. With up to 50 strands, memory fell from about 210 to 140 MB; with about 3,200 real sessions it fell from 420 to 190 MB, and processor use from 4.6% to under 2%.
- Finished sessions keep only their last question and answer in memory. Opening one reads the rest back from its transcript; a very long one can take a moment to fill in.
- With 3,000 strands or more, Nova animates at a steady 30 fps while you do not touch it; it managed about 35 before.
- The glass of the bottom bar and the cards is less dark in the middle and keeps the colour of what is behind it.
- Cards have a slightly wider blank border, and only that border bends the strands, so text and icons always sit on a calm background.
- Fixed: with a limit on the number of strands, Nova could read the same transcripts over and over and keep one processor core busy.
- Fixed: the Install Nova and sign-in buttons on the bottom bar had a rounded square behind them when you hovered; they now light up and press like the other buttons.

## [0.4.15] - 2026-12-17

- Claude chats start answering sooner: the first message no longer waits for slow MCP servers to connect. A one-word reply took about 4.5 seconds instead of 11 in tests. Slow servers join the chat as soon as they are ready.
- The mode button on the bottom bar shows the mode of the chat in focus. With no chat in focus it shows the mode for new agents, or the last one you used (#263).
- Fixed: a chat that was stopped but still open in Nova could not be deleted from the session list. Only a chat that is still working has to be stopped first (#262).
- Fixed: "% ctx" was too high on Sonnet 5.5 and Haiku 5.5 chats, and did not match the context card when chats compact at 40% (#264).
- Fixed: the strand of a chat waiting for your next message never faded. It now fades after the time set in Settings > Visual; the chat stays open in the session list.
- Fixed: a chat that resumed took the mode picked on the bar instead of keeping the one it started with.

## [0.4.14] - 2026-12-17

- Chats, Settings, the session list and the other cards are the same glass as the bottom bar: strands bend at the edge and melt into a near-black middle, and the outline is faint. The light that runs round a working chat stays (#254).
- Allow once, Always allow and Deny are plain icon buttons. Hover one to see its name.
- Less colour: line counts, the bell, the `☰` button and its count, the permission and error icons, and the rule that Always allow would add are now plain.
- Fixed: the bottom bar jumped when you pinned or unpinned a button, and a pinned row's pin had no point (#261).
- Fixed: the hint in the session list's search field was cut off mid-letter; it now ends in an ellipsis.

## [0.4.13] - 2026-12-17

- Settings and Release notes are wider, with a search field across the top and a list down the left: the sections of Settings, each with an icon, and every version in Release notes. The release notes search keeps the versions that contain your text and highlights it (#259).
- A chat's tool calls show in the Messages tab, under the message they followed: the last three, with the earlier ones behind a click. The Tool calls tab is gone; turn off Settings > General > **Tool calls in the Messages tab** to get it back (#256).
- The Settings gear is back on the bottom bar, and the session list moved to the first row of the `☰` menu. Rest on any row of that menu and click its pin, or press `P`, to put it on the bar (#260).
- A coordinator can pick the mode (fast, persistent, eco, feather or none) of the chats it starts, and a workflow rule can set one too. The mode button on the bar shows the icon of the mode that is on, or of the last one you used (#253).
- Fixed: the bottom bar's menus and their tooltips opened under the cards. They now open over them (#255).

## [0.4.12] - 2026-12-16

- A small ring next to a chat's "% ctx" fills with the context used. Click it to see what fills the window: system prompt, tools, memory files, messages and more, each with its tokens, and how much is left (#248).
- Settings > New agents > **Compact at 40% of a 1M context** makes Claude chats sum up their older messages near 400K tokens instead of when the context is almost full. It is off by default and applies to new and resumed chats.
- Fixed: messages you sent from the Claude app through Remote control did not show in the chat in Nova.

## [0.4.11] - 2026-12-16

- Menus, tooltips, the usage card, the command palette and the colour picker match the bottom bar: near-black, with a faint outline and rounder corners.
- The highlight in every menu and dropdown glides to the row under the pointer (#249).
- The highlight in every navbar stretches to the section you pick, then lets go of the old one (#250).
- Fixed: a chat card's content flashed for a moment when you switched tabs (#250).

## [0.4.10] - 2026-12-16

- The bottom bar is clear glass: a pill with round ends that bends the strands and stars behind it, most at the rim. Its middle stays dim so the labels read well. Over empty space only a faint outline shows. In high contrast it stays solid black.
- The bell on the bottom bar has no orange background, and highlights on the bar are round like the bar.

## [0.4.9] - 2026-12-16

- A link to a file in a message opens in the chat's Preview tab instead of your default editor (Windows): Markdown as a formatted page, code in colour at the linked line, and images, PDFs, web pages and Office files. The open button beside the address still opens the file in your editor.
- Markdown in the Preview tab shows GitHub's coloured notes, tips and warnings, follows links to other files, and Back returns to the file before.
- The [guide to the modes](https://github.com/joezhuo2/nova/blob/main/docs/modes.md) says which mode to pick, what each one changes and what to watch out for.

## [0.4.8] - 2026-12-16

- Feather mode in the bolt menu: Eco with a lower quality target, at low effort. In tests on nine tasks it cost 57% less and finished 64% sooner, and quality was 1 point lower, mostly on Haiku. Best for small, clear tasks.
- A new page says [when to use each mode](https://github.com/joezhuo2/nova/blob/main/docs/modes.md), and when not to.

## [0.4.7] - 2026-12-16

- Eco mode in the bolt menu: new agents read less, take fewer steps and reply shorter. In tests on nine tasks it cost about a third less and finished sooner for the same quality, on Opus, Sonnet and Haiku. Other providers get the same instructions, not measured yet. Your effort setting stays. [How it was measured](https://github.com/joezhuo2/nova/blob/main/docs/modes/eco.md).
- The bolt menu is a row of icons. Rest on one for its name and what it does. One mode is on at a time.
- Images you send show as pictures in the chat's messages instead of file paths. Click one to open it.
- Quitting or updating while agents run asks in a card in Nova's own style, with the names of the agents.
- Fixed: the taskbar, Start menu and notifications still showed the old icon after an update.
- Fixed: file cards showed twice in a chat's messages and could push the newest message out of view.

## [0.4.6] - 2026-12-16

- The app icon is the tray icon's star, in the taskbar, Start menu and installer too (#247).
- Fixed: the whole app froze for a moment about once a second while sessions without a transcript were open, most of all with many strands on screen.

## [0.4.5] - 2026-12-16

- A chat you start opens its card with its messages showing.
- `Alt+L` starts a new coordinator chat for the open chat's project, or for the project whose folder is on the bar.
- Settings moved from its gear on the bottom bar to the top of the More menu. `Ctrl+,` still opens it.
- Settings has a Visual tab for display, scene and bar, strands and strand colours. General keeps alerts, the app, and the terminal and editor.
- Blinking stars: stars in the background blink now and then. On by default, and off while Reduce motion is on.
- Star density: Low, Medium (as before) or High.
- The Fast mode switch left Settings. It stays in the bolt menu on the bar.
- Removing a project asks first. Remove, Add, New, Folder and the buttons that confirm them are icons with a tooltip in the Projects card.
- Fixed: a chat title cut off in its card had no tooltip. Resting on it shows the whole title.
- Fixed: resting on a table cell whose text is cut off showed only how long ago the message came. It shows the whole cell.

## [0.4.4] - 2026-12-15

- Shared memory reaches Claude agents on its own: a chat or subagent is shown the goal, decisions, failed attempts and other entries when it starts, and new entries from other agents after its next tool call, each once. Chats on other providers still read it themselves.
- A coordinator that resolves a thread is asked to retire outdated memory entries and to save lasting facts where your instructions keep long-term notes. It also resolves threads once their work is checked, even if the branch is not merged.

## [0.4.3] - 2026-12-15

- Projects have a coordinator: Start on the new Threads tab opens a chat that splits what you ask into threads, hears when one finishes, fails or needs you, and posts an update. The coordinator and its threads share one memory for the project.
- The Threads tab, in place of Sessions, groups threads as Ready for review, Waiting on you, Working, Landing, Idle and Resolved, each with Resolve or Reopen. Other chats in the folder are listed below them.
- Pause on the Threads tab stops a project's coordinator and threads and holds its messages and scheduled prompts until you resume.
- A project can hold several folders, added on its Settings tab (Defaults before). New chats in the project can read and edit all of them.
- Chats that call other chats can have 20 open at once, up from 5, and are told when one finishes, fails or has waited a minute for you. They can also give a chat a title, start it in its own git worktree, and resolve it when it is done.
- The tray icon's menu has switches for notifications, quiet hours and launch at login (#244).
- Fixed: scrolling up in a long chat stopped at its last 64 messages. It now loads back to the first one as you scroll.
- The README is shorter; the details are in `docs/`.

## [0.4.2] - 2026-12-14

- Fixed: a chat whose permission request was answered by Auto mode on another provider, or by a Nova permission rule, waited forever at that request. The answer now reaches the chat.
- NOVA.md: a line that holds only an import (`@notes.md`) is written out as that file's text in every file but `CLAUDE.md` and `QWEN.md`, because Codex, Kiro and the other CLIs do not read imports. Starting a chat writes the files again when an imported file changed.
- A model its provider no longer lists leaves the model list. The provider lists are read again every six hours, not only when Nova starts.

## [0.4.1] - 2026-12-14

- A Markdown file opened in a card shows as its rendered preview. Two icon tabs in the file's header switch between the preview and the text, and the text is where you edit.
- Settings > New agents is grouped under headings: Agents, Pull requests, Chats, Unified agents, Folders and environment, Limits and prompt, Machines.
- Usage history has a second tab bar under the chart that switches between By provider and By project.
- Permission rules: Add, the verdict, Save, Edit and Delete are icon buttons with a press animation and a tooltip.
- Fixed: Esc after Add in Permission rules left the Add row highlighted.
- Fixed: a provider's Update button in Setup showed its progress as Claude Code's and then checked Claude Code again. It now shows on that provider's own row.
- Fixed: a long chat with no title of its own could lose its name or take a different one after a restart. It keeps its first prompt.
- Fixed: the chat card's tab row could cut off Preview. The tabs narrow to fit the card.
- Fixed: the Memory card's group titles and the line under them sat too close together.

## [0.4.0] - 2026-12-14

- Shared memory (Settings > New agents, off by default): a chat and the agents it starts keep the task's goal, decisions, facts, failed attempts, tests and blockers in `.nova/context` in the project, with tools to search and add to them. A chat that started a subagent gets a Context tab (Ctrl+7) to read and edit the files. The folder is kept out of git.
- One instructions file for every CLI (Settings > New agents, off by default): the Memory card keeps one NOVA.md per level and writes CLAUDE.md, AGENTS.md, GEMINI.md and the other CLIs' files from it. Adopt takes over the files you already have without changing a byte, a `nova:only` block goes to the CLIs it names, and a file changed outside Nova is never overwritten.
- Share MCP servers and skills with every CLI (Settings > New agents, off by default): Connectors and Skills rows get a Share chip that writes a server or skill into each provider CLI's own config, and Take back removes only what Nova added.
- Permission rules, in the More menu: Nova's own deny, ask and allow rules are checked against every provider's permission requests before one reaches you. Always allow also saves a Nova rule for the folder.
- Handoff (Alt+G or the chat's menu) asks where the fresh chat runs: any signed-in provider and model, with the chat's own model picked so Enter works as before.
- A chat that stops on a usage limit or the spend cap offers to continue on another provider or account. Settings > Providers > Continue on another provider when one runs out (off by default) does it by itself, in the order you rank.
- Continue a chat when its usage limit resets (Settings > New agents, off by default) tells a chat that stopped on a usage limit to carry on about a minute after the reset.
- Workflows, in the More menu: rules that pick the provider, model and effort for a Nova action, a prompt prefix or keywords. The prompt bar shows the rule it will use, and Alt+W uses the bar's model instead.
- Usage history counts Gemini, Copilot, Grok, opencode, Kiro and Antigravity sessions too, and a By provider section shows each provider's share of sessions with its auto-fix CI pass rate and accepted diff hunks.

## [0.3.29] - 2026-12-14

- Ctrl+K opens a command palette: type to find any More menu row, the open chat's menu, a hotkey, a setting or a session, and Enter runs it.
- Ctrl+Alt+Space opens a small prompt box over any app, even with Nova in the tray. Enter starts a new chat with the bar's folder, model, effort and mode.
- Chats have a Preview tab (Ctrl+6): a live embedded browser on the chat's dev server. The agent can navigate it, take a screenshot of it and read its console. Windows only; it uses the WebView2 runtime that ships with Windows 11.
- Documents, spreadsheets, decks, PDFs and web pages the agent makes show as cards in the chat and in the Files tab, with Preview, Open and Show in folder.
- Dictation uses a local Whisper model, so file names, identifiers and ordinary words come out right. The model (148 MB) downloads on first use of the microphone, and audio never leaves your PC.
- Voice chat (Alt+Shift+V) talks with the open chat hands-free: it sends what you say when you pause, reads the reply aloud without its code, then listens again. Esc ends it.
- Setup shows each provider CLI's version, says when a newer one is out and updates it from a button. Check again looks them all up.
- New project has a Folder button that picks the folder new projects are made in, and remembers it.
- A project's Memory tab lists, edits, creates and deletes its memory files in place instead of sending you to the Memory card.
- Pinned chats open again, still pinned, the next time Nova starts.
- Menus can show group headings and a dimmed hotkey at the right end of a row.
- Fixed: sessions older than the hide time came back when Claude Code rewrote their transcript. The fade now counts from the last message, not the file time.
- Fixed: usage credits went stale. They are asked for again every minute while a chat works and once after its last turn.
- Fixed: the stats line kept showing "API error, retry 1 of 10" for the rest of a turn after the retry worked. It shows only while the retry counts down.
- Fixed: the session list's pin lost its needle when pinned.

## [0.3.28] - 2026-12-13

- Usage history counts Codex sessions too, and charts tokens per model in each model's strand colour instead of by family. The bars grow in when you switch between 7 days, 30 days and All time. The first open after the update reads every transcript again.
- Usage history leaves scratch, temp and agent worktree folders out of the project list; their tokens still count in the totals and the chart.
- Import previous sessions is a card instead of a menu, with an Import all button that brings every listed session in a few at a time so the window stays smooth.
- The Connectors card has Active and Browse tabs: the servers you have, and the places to add more.
- The Setup card's buttons are icons with a tooltip, and they squeeze when pressed.
- Cards opened from the More menu (Background tasks, Scheduled prompts, Claude Code settings, Usage history, Connectors, Skills and plugins, Setup, Import previous sessions and Release notes) all open at one size.
- Counts on the bar, the More button's badge and the session list count up or down to new values, like the numbers in usage history.
- Fixed: with two or more chats open that each asked a question, none of the answers could be picked or sent.

## [0.3.27] - 2026-12-12

- The Linux and macOS downloads are back: v0.3.26 shipped only the Windows installer because a test used a Windows-only path. No change in the app itself; see 0.3.26 for that release's changes.

## [0.3.26] - 2026-12-12

- Chats with other providers (Codex, Kiro, Gemini and the rest) are listed again after Nova restarts and resume in place where the provider can load saved sessions. One that cannot shows its last messages, and sending starts a new chat in the same folder that carries a short handoff of them.
- Attached, pasted or dropped images and PDFs reach Claude as image and document blocks instead of file paths, so it no longer spends a Read call on each. Codex and ACP agents that accept images get them too. Very large files still go as paths.
- Nova keeps an error log in its app data `logs` folder: crashes with a backtrace, agents that fail to start, chats that end with an error and their last error output, and update failures. Show log on a failed chat opens the log at that chat's error.
- After Nova closes unexpectedly while chats are working, the next launch offers to resume them. After an update, they resume by themselves.
- Updates install by themselves: Nova downloads a new version in the background and installs it once you have been away for a few minutes and no chat is working, or when you quit, then reopens as it was. The update notification has an Install now button, and Settings > General > App has an Install updates automatically switch, on by default. Linux and macOS still only notify.
- The session list can star sessions (starred ones sort to the top), archive them (hidden from the list and the scene until the eye button shows them), group rows under project headers, and select several with Ctrl+click, Shift+click or Ctrl+A to delete them together.
- Alt+O focus mode fills the window with the open chat and hides the scene and the session list; Alt+O again or Esc puts the chat back where it was.
- A notification when a usage window reaches 60%, 75% and 90%, once per step per window, with a switch in Settings > General > Alerts, on by default.
- Settings > General picks the Terminal tab's shell from the ones installed: PowerShell 7, Windows PowerShell, Command Prompt, Git Bash and WSL on Windows, or your login shell, bash, zsh and fish elsewhere.
- Settings > General picks the editor for file links (VS Code, Cursor, Zed, Sublime Text, Notepad++, JetBrains IDEs and others found on your PC), and links open at the line in it.
- Transcript search answers from an index kept on disk and updated in the background, in under a tenth of a second instead of up to a minute and a half. Find in a chat also searches messages older than the 64 it holds, and stepping to one loads it.
- Fixed: messages over 4,000 characters were cut off with "…", and copying or editing one used the cut text. Messages are now kept and shown in full, and long streamed replies stay smooth.
- Fixed: a picked strand colour that is not one of the presets still showed the rainbow swatch.
- Fixed: deleting a session, exporting a transcript and planning an undo no longer pause the window while they read the disk.
- Fixed: the CLAUDE.md and Memory editors are focused after Create, so typing is not lost.
- Fixed: hover tips in the Projects and Memory cards sit beside their row instead of covering the row above.
- Fixed: Ctrl+V followed at once by Enter sends the pasted text instead of dropping the Enter.

## [0.3.25] - 2026-12-12

- Models your plan does not include stay in the model menu, dimmed, with a note such as "Not on your ChatGPT Free plan", and cannot be picked or reached with the model hotkey. Fable is locked on Claude Pro (it is billed only to usage credits there), and Codex models other than GPT-6 Luna on ChatGPT Free and Go. Before, Fable was hidden on Pro and Codex models were never checked.
- Settings > Accounts shows your plan: the Claude login in use says Claude Max, Claude Pro and so on in its chip, and the Codex sign-in row shows your ChatGPT plan instead of Signed in. Rows whose plan is not known look as before.
- Settings > Providers is grouped under Providers, Usage on the bar and Models, and the Usage numbers on the bar and Provider letters on the bar switches moved there from General.
- The bar's session list, usage rings, bolt, settings and More buttons squeeze a little while pressed.
- In the one-set usage ring layout, clicking to the next provider keeps the usage card open and switches it to that provider, instead of hiding it until the pointer leaves.
- Fixed: sending a long prompt to a new chat froze Nova for a few seconds while the agent started. The prompt now waits in the background until the agent reads it.
- Fixed: a collapsed thinking row's chevron, and some switches and buttons, could flicker at certain scroll positions.

## [0.3.24] - 2026-12-12

- A bolt button on the bar, left of the gear, opens a menu with Fast mode and Persistent mode for new agents. Persistent mode lets a Codex chat keep working on one task for up to 24 hours; it applies only to models whose Codex catalog offers it (GPT-6.3 Astra on Codex 0.177.3 or newer), and the menu says when none of yours does.
- Import previous sessions in the More menu lists older sessions of every provider you have on (Claude, Codex and Kiro), newest first, with their provider, folder and age. Picking one brings it back into Nova to read or continue.
- The Claude Code settings card is split into pages, General, Permissions, Environment and Subagents, with a navbar like the Settings card; the User, Project and Local scope pills sit beside it when the card is wide enough, otherwise below it.
- Release notes have a back to top button in the bottom right corner once you scroll.
- Each row in Background tasks shows its full name, whether it is a shell or an agent, the chat that started it and how long it has run on hover, and a long name ends in an ellipsis.
- The More menu shows the background task count on its Background tasks row, so the count on the menu button says where it comes from.
- Nova draws fewer frames while another window has focus: working strands animate at 30 fps and the idle scene at 10 fps.
- Fixed: upgrading your Claude plan did not show the models it unlocks. Nova now asks the CLI for the account's models at start and when its window regains focus (at most every 10 minutes), adds any new Claude model and rechecks the plan.
- Fixed: Escape did not close the bar's More menu after it was opened with a click; it now closes it, the bolt menu and the import list.

## [0.3.23] - 2026-12-11

- Each provider's usage rings have their own hover card, shown over those rings, instead of one card listing every provider. A click pins the card of the rings you clicked, a click on another provider's rings switches to theirs, and Enter on the focused rings steps through the providers.
- Kiro CLI runs that a Claude Code chat starts from its shell, such as the kiro-delegate skill's `kiro-cli chat --no-interactive`, show as subagent strands of that chat, with their steps, file edits and context share. Kiro's usage ring refreshes when such a run ends, at most once a minute, even with no Kiro chat open in Nova. `nova --agents` lists them too.
- Fixed: the Needs you bell counted agents that had only finished their turn. It now counts only agents waiting on a permission, a question or a plan.
- Fixed: resizing a chat card that was shorter than its usual size jumped. A sideways drag no longer stretches it to full height, taking hold of the bottom edge no longer moves it, and the card keeps the height it was dragged to instead of shrinking back to its messages.

## [0.3.22] - 2026-12-11

- Settings > General and Settings > Hotkeys are grouped under subheadings: Display, Alerts, Scene and bar, App, Strands and Strand colours; Chat, Chat card, Scene, New agents, Nova, Pull requests and Message box. The two quiet settings now sit with the other alerts.
- `docs/design.md` describes the interface as it ships.

## [0.3.21] - 2026-12-11

- Chats can call other chats: a switch in Settings > New agents, off by default. While it is on, a new chat gets tools to start a chat on any other account, provider or model, send it a message and read its reply. An API-key chat can hand work to a subscription chat, a Claude chat to Codex or Kiro, and the reverse. The called chat is a normal chat titled "From <caller>: …", so you see it and answer its permission requests. It never gets a more permissive mode than its caller, cannot call further, runs only in the caller's folder or a folder Nova already knows, and one chat can start at most 5. Chats that are already running keep what they started with.
- A Codex chat asks in Nova before it uses an MCP tool, instead of having the call refused.

## [0.3.20] - 2026-12-11

- A chat card is only as tall as its messages need, up to its usual size, and grows as messages arrive. In a short window the stats row moves into the card's header.
- A failed chat shows a strip with the cause, a Retry last message button and Show log, which shows the session's transcript file.
- The stats row uses plain clock and wrench icons instead of colour emoji, and the time reads like "6s ago".
- "failing CI" is no longer red in the stats row, and it dims while a permission is waiting.
- A chat waiting on a permission says so in its message box instead of offering to resume the session.
- The hover card leaves out context, tokens and time until something has reported them, instead of showing zeros.
- The chat card's title no longer starts with a model-coloured dot, which read as a status light.
- Fixed: a status line command that exits without reading its input always shows its output on macOS and Linux.

## [0.3.19] - 2026-12-11

- Needs you: a bell with a count at the right end of the bar shows how many agents wait on you, for a permission, a question, a plan or a reply. Hovering lists them, and a click or `Alt+U` opens each in turn, permissions first. It hides at 0.
- The usage rings show the higher of their percentages beside them once it passes 60%. Settings > General has a switch for these numbers and one for the provider letters next to the extra ring sets.
- The More menu is grouped with separators, and "Claude settings" is now called "Claude Code settings".
- The More button shows the number of running background tasks on a badge, instead of only turning blue.
- The folder, model, effort and mode menus mark the current choice with a checkmark.
- The session list button shows a sidebar icon and the More button a hamburger.

## [0.3.18] - 2026-12-11

- Every provider that is switched on gets its usage rings on the bar, empty until it reports, in side-by-side and in click-to-cycle mode.
- Fixed: Kiro's usage ring stayed empty. Kiro 3.10 no longer answers the usage question inside a chat, so Nova asks a short-lived second Kiro process.
- Fixed: a Kiro chat showed 0% context and 0 tokens. Nova reads the context share Kiro reports; Kiro reports no token counts, so the token figure is worked out from that share.
- Fixed: a Kiro sub-agent's work was merged into its parent chat. It now gets a strand of its own.

## [0.3.17] - 2026-12-11

- The Diff tab shows a Jupyter notebook cell by cell: changed, added and removed cells, each with a line diff of its source, instead of raw JSON cut off with "…". Outputs are left out. A notebook that cannot be read as cells keeps the JSON diff, with long lines wrapped.
- Cards over the nucleus and strands look calmer: the blurred glass behind them is dimmer and turns grey where the scene is bright, so rows no longer sit on orange and red blobs.

## [0.3.16] - 2026-12-11

- Scene labels go first to the agents that need permission, failed or wait for you, then to working ones. When labels are left out for lack of room, the folder label shows how many as `+N`.
- A waiting agent shows a speech bubble instead of a clock, and the label you hover or select spells out its status.
- A working agent shows the same orb in the session list as on its strand, and the session list uses the same status words as the labels and the hover card.
- Folder labels are smaller, letter-spaced sans text, so they no longer read as agent titles.
- The permission buttons say Allow once, Always allow and Deny, Always allow is no longer first, and the rule it would save is shown above the buttons.

## [0.3.15] - 2026-12-11

- `Tab` and `Shift+Tab` move keyboard focus between controls, as they do elsewhere on Windows. Folding a card moved to `Alt+Z`, and stepping through the agents in the scene to `Alt+N` and `Alt+Shift+N`. All three can be changed in Settings > Hotkeys, and a key you already set keeps its action. In the message box `Tab` still takes a suggestion or a completion.
- Pasting with nothing open starts a new chat with the pasted text or image, like typing does.
- Sessions that need permission or failed stay at the top of the session list under every sort.
- Fixed: Enter pressed right after typing could send the message without its last characters.
- Fixed: the usage details opened behind an open card or the session list.
- Fixed: Settings read the accounts folder every 2 seconds, and renaming or rewinding a session read its transcript before the window could draw again. Both now happen in the background, and accounts are read again when a card opens and when you come back to Nova.

## [0.3.14] - 2026-12-10

- Fixed: picking a model for a running chat that its plan cannot use, such as Fable without usage credits, showed the new model on the card, then went back to the old one when the chat next replied. Claude Code had refused the change and Nova did not read its answer. The card now keeps the model the chat really uses, and a notice gives Claude Code's reason.
- Fixed: on a Claude Pro plan the model lists offered Fable, which Pro cannot use. Nova reads the plan from `claude auth status` at start and after you switch accounts, hides Fable from the bar, `Alt+M` and project defaults, and moves a Fable default to the first model left.

## [0.3.13] - 2026-12-09

- Projects: the More menu's Projects card keeps folders as projects. Add a folder you already have, or type a name and Nova makes `Documents\Nova\<name>`. Opening a project sets the bar's folder and the project's own model, effort and permission mode, and shows five tabs: Instructions edits the folder's `CLAUDE.md`, Pinned files lists the files sent as `@` mentions with the first message of every new chat in that folder, Memory opens the Memory card for it, Defaults sets its model, effort and mode, and Sessions lists its past chats. Remove only forgets the project, with Undo, and leaves its folder alone.
- Fixed: after signing in to Copilot or Antigravity in the console Nova opens, the Setup card and Settings > Accounts show it as signed in. Nova read the wrong name in Copilot's file and never looked in the OS key store, where Antigravity keeps its sign-in.
- Fixed: `nova --demo` no longer saves settings, so its placeholder projects and remotes cannot replace your own.

## [0.3.12] - 2026-12-09

- macOS and Linux: Nova builds and runs there, and a release carries an archive for each. There is no tray, splash, global hotkey, dictation or Launch at login, so closing the window quits. Settings are kept in `~/Library/Application Support/nova` or `~/.config/nova`, API keys in the Keychain or the Linux keyring, alerts come through `osascript` or `notify-send`, and a found update opens the release page. The Linux build was run under WSL; the macOS build has not been run by hand yet.
- Handoff: the Handoff row in a chat card's ⋯ menu, or `Alt+G` for the open chat, asks the chat for a summary and starts a fresh chat from it with the same folder, model, effort and mode. It is meant for a chat near its context limit, and works on a chat that is running in Nova: send a reopened chat a message first. Stop cancels it.
- Undo one turn: a message's Rewind menu has "Undo this turn's file changes", which puts back only the files that turn changed and leaves the chat as it is. A second click confirms it, a file the turn created goes to the Recycle Bin, and Redo in the same menu brings the changes back.
- Drafts: text typed into a chat and not sent is back in that chat after a restart.
- Keep awake: a switch in Settings > General keeps the computer from sleeping while agents work.
- Quiet hours: Settings > General holds notifications during hours you type, such as `22-7`, and on Windows while an app is full screen. When the quiet time ends they arrive as one notification.
- The More menu has a Check for updates row, which installs an update once one is found.
- Icons draw from a bundled icon font where the Segoe icon fonts are missing, and code uses an installed monospaced font where Cascadia Mono is missing.

## [0.3.11] - 2026-12-09

- Dispatch from phone: the More menu's row or `Alt+D` keeps Claude Remote Control running in the bar's folder, so agents you start from the Claude app or claude.ai/code show up in Nova as strands. It comes back after a restart and retries by itself if it stops.
- Messages show images inline, Mermaid diagrams as pictures with a button for the source, and LaTeX maths typeset inline and as display equations.
- File paths in a chat, such as `src/ui/bar.rs:4012` or a Markdown link to a local file, are links that open the file at that line in your editor.
- Find in chat marks every match, counts matches instead of messages, and `Enter` steps to the next one with a brighter mark and scrolls it into view.
- Jupyter notebooks show as cells with their outputs: a notebook Read and a NotebookEdit call in Tool calls, and a notebook opened from Files.
- A chat that runs a workflow or messages teammates gets a Workflow or Team tab: phases fold open over their agents, messages show as from → to lines, and a teammate row opens its chat.
- The Setup card lists the other providers that are on, each with whether its CLI is installed and signed in, and Download and Sign in buttons.
- Fixed: hovering the usage rings and clicking them showed two different tooltips. Resting on the rings now shows the same details a click pins open.

## [0.3.10] - 2026-12-09

- Dictation: the mic button in the message box, or `Alt+V`, turns speech into text at the caret with Windows' own offline speech recognition. The button, `Alt+V` or `Esc` stops it.
- Cloud sessions: `/cloud`, the More menu's Cloud session row or `Alt+K` sends a prompt to a new session on claude.ai/code. It shows in the session list with a cloud icon and its link, and Teleport in its ⋯ menu or `Alt+T` brings it into a local chat.
- The session list search also looks inside every transcript. Matching lines show under "In transcripts", and picking one opens that session with the words marked.
- Keyboard: cards, the session list and menus have a focus ring. `F6` (or `Tab` where it has no other job) puts it on the first control, `Tab` and `Shift+Tab` move it, `Enter` or `Space` presses the control, and `Esc` leaves. In the session list `F2` renames and `Delete` deletes the focused session. The colour picker works with the arrow keys.
- Find in chat marks the matching words, not whole messages, and searches thinking blocks too.
- Diff tab comments, the size of a resized chat, and the session list's pin, place, size and fold are kept across restarts.
- Vim keys gain counts (`3w`, `2dd`), yank and paste (`y`, `yy`, `p`, `P`) and visual mode (`v`, `V`).
- JPEG, GIF, WebP and BMP images show previews, not only PNG.
- Auto mode approves tool calls in provider chats, and Settings > Accounts shows "Signed in" beside a provider you are signed in to.
- The chat card's ⋯ menu shows an icon and a name on each row, with the description as a tooltip beside it, like the More menu.
- Rows that expand fold smoothly both ways, and opening a second connector folds the first one shut. The diff tab's unmodified lines and the plugin search results fold too, and more loading lines show the thinking orb.
- Question cards scroll their options, so Back and Submit are never covered and every option can be reached at any card size.
- The slash command list stays below the chat card while you type.
- A plugin update says which version it went from and to.
- Hovering a tool call in the Tool calls tab shows how long ago it ran.
- Fixed: card backgrounds vanished when about eight or more agents were working at once.
- Fixed: a thinking block's fold arrow floated above the chat when its header scrolled out of view.
- On Windows 10 the icons use Segoe MDL2 Assets instead of showing as empty boxes.
- With hundreds of agents the nucleus keeps its hot core instead of turning into a white blob.

## [0.3.9] - 2026-12-08

- The More menu shows an icon and a name on each row, and the description as a tooltip beside the row. Scheduled prompts moved into it from the bar.
- Usage history: 7 days, 30 days and All time are tabs, a click on Sessions or Tokens sorts the projects and a second click turns the order around, the totals line shows whole on hover, and counts past 1000M read in B.
- Skills and plugins opens at once: skill folders are read in the background. Its tabs glide, and the card keeps one size, as do Claude settings and Connectors.
- Rows that expand fold open and shut in the skills, marketplaces, connectors and subagents lists.
- Numbers that change often count to their new value: usage rings, the hover card, and the usage history totals and projects.
- A line that is loading shows the thinking orb before its text.
- Send feedback opens the new issue in the browser, not the Documents folder. The same fix covers every web link with a query, such as sign-in pages.
- Strands are drawn as smooth curves when the camera is close.
- The schedule card cuts long text with an ellipsis and shows the whole prompt on hover.

## [0.3.8] - 2026-12-08

- A chat's stats line shows the tokens used in the session as a short number (395K, 3.5M, 1.2B) between `ctx` and the time of the last message. The dots between its parts are gone, and a number that changes counts up to its new value.
- Remote folders: connector sign-in runs on the remote, rewind and edit-and-resend work for remote chats, saving a remote file no longer freezes the window or can cut the file short, and a refused password is always forgotten.
- Auto-sent review comments are sent once, not once for every minute the chat was busy.
- `Ctrl+Z`, `Ctrl+Y` and `Ctrl+Shift+Z` work in the file editor, and `Ctrl+Y` redoes text before it allows a waiting permission.
- A subagent message that waits for the chat to be idle is sent on its own, and Backspace brings it back as `@name text`.
- `/plugin` opens the Skills and plugins card, a folder that Claude Code refuses to add is no longer listed, and files imported by the organization's CLAUDE.md open read-only.

## [0.3.7] - 2026-12-08

- Antigravity and Grok join Settings > Providers. Each has a Download button, a sign-in row under Accounts, and its models in the model list. Grok chats have no plan mode.
- Usage rings for Codex and Kiro sit beside Claude's when the provider is on. A new setting under Providers shows them side by side or one set at a time, where a click shows the next provider and Shift+click opens the details.
- Message a subagent: its row in the session list has a send button (or `Shift+Enter`), and a chat message that starts with `@name` goes to that subagent. The main agent passes the text on.
- Frame rate, under Settings > General, replaces the Adaptive frame rate switch: 15, 30, 60, 120, 240 fps or Adaptive.
- Strands no longer shake when you zoom in close.

## [0.3.6] - 2026-12-08

- Windows notifications replace the tray balloons. Each names the chat and says what happened, a permission has Allow and Deny buttons, and a click opens the chat, starting Nova if it was closed.
- A Usage history card, in the bar's `⋯` menu or with `/stats`, charts tokens per day by model for 7 days, 30 days or all time, and lists projects by use. `/insights` or its button creates Claude Code's insights report and opens it.
- A long paste folds into a `[Pasted text #1 +141 lines]` token with a chip above the box to expand or remove it. The whole text is still sent.
- `Ctrl+G` opens the message in your editor, and each save there comes back into the box. `Ctrl+Shift+S` puts the draft aside and brings it back.
- `Ctrl+Z` and `Ctrl+Y` undo and redo in every text field. A removed schedule, connector, extra folder or remote has Undo on its notice.
- Next prompt suggestions: a switch under Settings > New agents, off at first. Claude Code's guess at your next message shows dimmed in the empty box, and Tab takes it.
- `/doctor` opens a Doctor card that checks the CLI, updates, sign-in, settings files, MCP servers, git and gh, each with a fix. No terminal opens.
- Release notes, in the bar's `⋯` menu, shows what changed in Nova and in Claude Code. Send feedback, `/feedback` and `/bug` open a new issue with the versions filled in.
- `/logout` signs out of Claude after asking once, and `/vim` turns Vim keys on or off.

## [0.3.5] - 2026-12-08

- Pull request automation: a chat's `⋯` menu has switches for Auto-fix CI, Auto-merge when green and Auto-send review comments, and actions for Address review comments, Review and Security review. Settings > New agents has their defaults and the merge method. Auto-fix stops after 3 tries, and auto-merge only merges a pull request that is open, mergeable, passing and not waiting on reviews.
- A Skills and plugins card, in the bar's `⋯` menu, has four tabs. Skills lists your, project and plugin skills and creates, edits and deletes them. Plugins updates and uninstalls. Marketplaces adds, updates, removes and browses them. Hooks moved here from Claude settings.
- `/add-dir PATH` gives an open chat another folder at once, with no restart. The chat's `⋯` menu adds and removes them, and a chat keeps its folders after a restart.
- A divider in the Messages tab marks where the conversation was compacted, with the token count before it.
- A pencil beside your own message puts it back in the box to edit and send again from that point, with or without restoring files.
- MCP prompts show in the slash menu as `/server:prompt (MCP)`.
- Connectors: click a server to see its tools, each with a switch that allows or denies it for new chats, and Server logs shows the server's newest log lines.
- Fixed: the mouse wheel scrolls a chat's `⋯` menu when it is longer than it can show.

## [0.3.4] - 2026-12-08

- SSH and WSL: Settings > New agents > Remotes keeps a list of other machines, and the bar's folder menu starts agents on them. The chat, git, the Diff, Terminal and Files tabs all run on that machine. A host key or a password is asked for in a card, and a password is kept in memory only.
- A Setup card installs the Claude CLI, signs in and updates it, with no terminal. It opens on start when the CLI is missing or signed out, and from the bar's `⋯` menu.
- A Memory card, in the bar's `⋯` menu or with `/memory`, lists every `CLAUDE.md`, rule and auto memory note the CLI loads, and edits, creates and deletes them.
- A Connectors card, in the bar's `⋯` menu, lists every MCP server and claude.ai connector with its state. It switches them on or off, signs in with no console window, and adds servers by hand, from a short list or from the public MCP registry.
- A file clicked in the Files tab opens beside the list with syntax colours and line numbers, and can be edited. `Ctrl+S` saves with the file's own line endings and asks before overwriting a file that changed on disk.
- Scheduled prompts: `/schedule every 30m PROMPT` or `/schedule daily 09:00 PROMPT` starts a new agent on a timer. A clock on the bar lists them.
- Claude in Chrome: a switch under Settings > New agents, one in each chat's `⋯` menu, and `Alt+B`. A browser permission shows the site with Allow once, Always allow this site and Deny.
- The bar has a `⋯` menu. Claude settings and Background tasks moved into it.
- A session's subagents show indented under it in the session list, with their state and run time. Click one to open its chat.
- Shift with the arrow keys, Home and End extends a selection in message text, by words with Ctrl.
- An open chat keeps one size on every tab.
- Many open chats stay smooth. Message heights are remembered, and the search for a chat's transcript no longer runs on the drawing thread, which caused a stutter every few seconds.
- Fixed: keys still held when Nova gains focus are ignored, so the show hotkey's letter no longer lands in the message box.
- Fixed: a slash command typed in full runs when you press Enter, even when a longer command starts the same way.

## [0.3.3] - 2026-12-08

- Permission cards have Always allow. It allows the request and saves the rule Claude suggests, so the same kind of request is not asked again.
- An MCP server that asks for input gets a form card in the chat, or a link to open, each with Decline.
- `/btw` asks a side question while the turn keeps running.
- Code blocks and the Diff tab colour their syntax. Links in a message open in the browser.
- `Ctrl+F` in the Messages tab searches the chat and steps through the messages that match.
- A hovered session in the session list has a pencil to rename it and a bin that moves its transcript to the Recycle Bin. `/rename` names the open chat.
- Claude settings has the output style, three switches for the command sandbox, and a Hooks list. It adds and removes MCP servers, searches the marketplaces to install plugins and switches them on or off, and creates and edits subagents. `/mcp login NAME` signs in to an MCP server.
- Settings > New agents has the most turns for one message, a spend cap for each agent and text added to the system prompt.
- Settings > General has Vim keys in the message box. Text you are composing with an input method shows underlined at the caret, and the candidate window follows the caret.
- Fixed: the Update button installs the update and restarts Nova. Before, the installer could start while Nova was still closing and stop without installing.

## [0.3.2] - 2026-12-08

- Settings > Providers: each model has a switch in place of its ×. A model that is off stays in the list in grey and leaves the model menu. The row that brought removed models back is gone, and models removed in an earlier version come back switched off.
- Hold Shift over a model's move buttons to send it to the top or the bottom of the list. The buttons' tooltips say so.
- Settings > General has a strand colour row for each model that is on, and one for all other models. The rows follow the model list. A colour chosen earlier for Fable, Opus, Sonnet or Haiku still applies to every model of that family that has no colour of its own.
- Settings > Accounts has a sign-in row for each provider CLI that is installed: Codex, opencode, Kiro, Copilot, Gemini and Qwen. It opens that CLI's own sign-in in a console window.
- `Alt+R` turns Remote control on or off for the open chat. Settings > Hotkeys can change it.
- Fixed: the session list is a card like the chats. Drag its header to move it, drag an edge or a corner to resize it, and fold it to its header with the chevron.

## [0.3.1] - 2026-12-07

- Fixed: an option of a question that is too long for its row ends in … where the card's border cut it off, and resting the cursor on it shows it in full.

## [0.3.0] - 2026-12-07

- A chat's ⋯ menu has Remote control. Turned on, the chat can be continued from the Claude app or claude.ai/code and its link is copied; the menu copies the link again or turns it off. A permission answered there clears its card in Nova.
- Settings > Providers turns on Codex, opencode, Kiro, GitHub Copilot, Gemini and Qwen. Only Claude is on at first. Each provider runs through its own CLI and sign-in, and one whose CLI is missing has a Download button in place of its switch.
- A provider's models join the model list. Where two providers share a model name, the provider follows it in brackets, as in `Opus 5.5 (Kiro)`.
- Settings > Providers lists the models under the providers: each can be renamed, moved up or down and removed, and one row brings the removed ones back.
- A command or edit that another provider's agent wants to run asks for approval on a permission card, like Claude's.
- Settings > Launch has Thinking lines. Turned on, new agents show a summary of their thinking in the chat.
- Not yet for other providers: their chats are not listed again after Nova restarts, and effort, the usage rings, `/context`, rewind and Remote control work with Claude only.

## [0.2.5] - 2026-12-07

- A reply appears as Claude writes it, in place of all at once when it is finished.
- Resting the cursor on a message shows how long ago it was sent.
- The stats line of a chat reads `ctx` for context, then ⏳ with the time since the last message, then 🛠️ with the number of tool calls.
- Settings > General picks what the current step line of a collapsed chat shows: the task in progress or else the latest tool, the latest tool, the latest file read or edited, the latest words, the latest error, or nothing.
- The settings card keeps one size on every tab: a short tab leaves space under its rows and a long one scrolls.
- The band of colour that swept through the title, task and message of a working agent is gone. The orb and the light round the chat's border show that it is working.
- Fixed: an agent started with no folder shows `none` for its folder in the bar, in place of its scratch folder's number, and the rings round the chosen strand colours fade with the settings card as it closes.

## [0.2.4] - 2026-12-07

- The bottom bar eases to its new width when the folder, model, effort or mode label changes, such as when you switch between chats.
- The usage tooltip lines its limits up in columns, shows a refresh icon before each reset time and names the week 7d. The details panel behind the rings grows open and shut like the bar's menus.
- The session list has a pin. Unpinned, it closes when you click elsewhere; pinned, it stays open. Each session shows a tooltip beside the list with its status, model and folder, and the next one shows at once as you move down the rows.
- Claude settings: model, effort and permission mode pick from dropdowns like the bar's. Removing an environment variable asks for a second click.
- `Up` in an empty message box brings back your last prompt, also after a restart, and in a session started elsewhere its own prompts. Prompts are kept in `prompts.json` beside Nova's config.
- `Down` on the last line of the message box moves to the end of the line, and `Up` on the first line to its start.
- A collapsed chat resizes from its top and bottom edges and its corners: dragging one opens the history under the pointer.
- Fixed: a chat dragged past its smallest or largest size answers the next drag at once, and selecting text in the message box with `Shift` and the arrows no longer shades the other lines.

## [0.2.3] - 2026-12-07

- A scene with hundreds of strands costs about half the CPU per frame. Strands nothing touches are simulated ten times a second, labels allocate nothing, and a frame no longer looks through every agent.
- Old sessions load on a thread of their own, newest first, so the window stays smooth while they appear. About 500 sessions load in 20 seconds where 350 took a minute.
- With a strand limit set, only as many sessions as the scene shows are read from disk, which saves memory. The hidden count includes the sessions left on disk.
- The scene draws every strand; it stopped at 256 before. Past 150 strands each is drawn with fewer filaments at the same brightness, and past 48 labels each keeps a thinner dark edge.
- Settings > General: each strand colour row ends in a swatch that opens a picker for any colour.
- A chat's corners resize it diagonally from a wider zone: along both edges near the corner and just inside it.
- Hovering a subagent strand bends that strand alone. Its siblings stay where they are and only their roots follow the parent.
- `nova --stats` prints where a frame's CPU time goes.

## [0.2.2] - 2026-12-07

- Text and labels use Inter and titles use Literata, the closest open fonts to the Claude app's sans and serif, in place of Open Sans and Lora.
- A collapsed chat shows the step its agent is on, or its last tool call, with the thinking orb in front of it.
- Settings has a search field that filters the rows of every tab. `Ctrl+F` focuses it and `Esc` clears it.
- Settings > General picks the strand colour of each model family and turns the cursor trail off or on.
- `Alt+F` cycles the folder for new agents through the recent folders.
- A subagent strand leaves along its parent in the parent's colour and width, then blends into its own, and stays attached while hovered.
- The strand limit counts subagents, never hides an agent that needs you, and says how many agents are hidden.
- Drop boxes have rounded dashed corners with their hint set in from the dashes.
- An unsent chat draft is kept when its panel closes and comes back when it reopens.
- Changing a value in the Claude settings card shows Saved with Undo.
- Menus open on the side with room for their rows and stay inside the window. Tooltips stay hidden while a menu is open.
- The bottom bar fits narrow windows: long folder and model names end in an ellipsis.
- A dragged or resized chat stays below the caption strip and above the bottom bar.
- Cards share one width, sit clear of the caption, fit their rows and scroll with a thin thumb when they overflow.
- Diff line comments show a "Commenting on file:line" chip. A side-by-side diff too narrow for its lines shows unified.
- Code blocks sit on a dark card, and the Terminal tab and task output use the same surface and padding.
- Padding is evened out across tooltips, tabs, chips, rows, placeholders and card headers.
- The session list shows a scroll thumb, and the session, Settings and diff file searches have clear buttons.
- `F6` with arrows or `Tab` reaches every bar control, and `Tab` skips strands that are off screen.
- Fixed: a word starting with an emoji, CJK or a curly quote no longer crashes the prompt, the Git item in the card menu opens its submenu, strand and folder labels stay out of the caption strip, a file dropped after a word gets a space before its path, and Escape clears the session search before closing the list.

## [0.2.1] - 2026-12-07

- Nova bundles its fonts: Lora for titles and Open Sans for text, with a medium Open Sans for labels.
- Motion settles without overshoot on shared 120, 200 and 320 ms timings. Menus and panels leave faster, panels rise into place, and buttons fade their hover and press in.
- Colours are tuned for linear blending, glass keeps less of the colour behind it, and code blocks sit on a hairline instead of a dark well.
- Slash commands, files in menus and diff file paths are set in mono.
- Stop is an icon button with its hotkey in a tooltip.
- Strand labels sit on a soft dark halo, fade back in once a panel or a nearer label clears them, and show the thinking orb while working, as does the chat header.
- The thinking orb sits to the left of the message being answered, which slides aside for it.
- The hover card fades in and out, with a larger serif title over smaller stats.
- Bar pickers are set in medium sans and keep their tooltip hidden while their menu is open. Permission rows join with a dot.
- A question from Claude shows as soon as it is asked, and an early answer is sent once the request lands. Options use rounded squares, and Other has its own field.
- Markdown prose reads at 1.5 leading, and tables line up in columns under a medium header and a hairline. The message box uses the 13 px message size.
- A chat's history hugs a short conversation and grows upward as messages come, up to its usual height.
- Fixed: a pasted image goes straight to the attachments instead of flashing its path in the prompt, a text selection no longer highlights repeated lines or other cards, and card dropdowns close on Esc before their card, when the card closes or loses focus, and on any click outside them.

## [0.2.0] - 2026-12-07

- Rewind: hover a message you sent to fork the chat from before it, with or without restoring the files changed since.
- Settings has Accounts: Claude logins, API keys kept in Windows Credential Manager, and Bedrock and Vertex profiles. New agents use the account you pick.
- A Claude settings card edits settings.json at user, project and local level: model, effort, permission mode, allow, ask and deny rules, and environment variables.
- The Diff tab can show session edits, the working tree, a branch or a commit, and can search its files. Runs of unmodified lines fold away; open one to read it and click again to fold it. Unified or Side by side is its own dropdown.
- Usage on the bar is two rings, the 5-hour window inside and the week outside. Each turns yellow, orange and red as it fills; hover for every limit, Fable usage and credits.
- A permission request reads "Tool | description" with the command or path on its own line.
- The card header's ⋯ menu holds git, Fix CI, the terminal, Claude settings and export. `Ctrl+E` exports the focused chat.
- Settings can turn off the empty scene hint, take the fade time as typed minutes (0 never fades) and limit how many strands show (0 for no limit).
- New hotkeys: `Ctrl+Tab` and `Ctrl+Shift+Tab` change tabs, `Ctrl+J` opens background tasks, `Alt+H` turns hover tooltips on or off.
- An empty scene says "Type to start an agent" under the nucleus.
- Thinking rows open from a labelled button and shimmer while Claude is thinking.
- Menus and folds share one timing. Menus show each row's description and hide the text under them, and tooltips show at once as you move between controls.
- Sessions, export and rewind find sessions in every Claude config folder, each account's included.
- The sessions list starts at the top and has a Back to top button. Tool names in the Tool calls tab are frost blue, and lists sit on more frost so strands no longer smear behind text.
- Fixed: setting the fade to Never no longer hangs Nova, the sign-in button clears once you sign in, and the session list button sits in the bar.

## [0.1.8] - 2026-12-07

- A session list opens beside the bar with `Ctrl+B`, where you can search and sort every session.
- Nova answers `/context`, `/status`, `/cost`, `/mcp` and other slash commands itself, and the slash menu lists them first.
- Each card shows its branch, pull request and CI status. A git menu can commit, create a branch or open a PR, and failing CI can be sent to the agent to fix.
- Each card has a Terminal tab (`Ctrl+5`) with a PowerShell in the project folder. It has a blinking caret, word keys, drag-to-select and copy, and colours that match Nova.
- A sign-in button appears on the bar when the session is signed out.
- Settings has tabs for General, New agents and Hotkeys.
- Images in a prompt show as thumbnails above the message box. Click one to remove it.
- The Diff tab shows every changed file in a tree. Click a line to comment on it, then send the comments to the agent. Drag to select code and copy it.
- A Background tasks button on the bar lists each agent's running tasks, with their live output and a button to stop them.
- Glass cards have one even tint from edge to edge.

## [0.1.7] - 2026-12-07

- A download button appears beside the gear when an update is found, and turns into a spinner while it downloads.
- The bar shows Fable usage and extra-usage credits when your plan reports them. Usage is saved, so it shows as soon as Nova starts.
- Messaging an ended session continues it on its own strand instead of starting a copy.
- A thinking orb sits beside the instruction and the to-do item an agent is working on.
- Settings has a New agents section: worktree per session, fast mode, 1M context on Sonnet, extra folders agents can use, and environment variables in `env.txt`.
- Glass cards, message sections and code blocks are darker.
- Stardust only trails the pointer over the background, not over cards.
- Fixed: the filled pin keeps its needle, and the chat tabs lose the extra padding around the highlight.

## [0.1.6] - 2026-12-07

- The chat tabs are a segmented navbar whose frost blue highlight stretches toward the tab you pick.
- `Ctrl+R` searches earlier prompts; press it again for older matches.
- A chat shows the output of your `statusLine` command beside its stats.
- A rate limit shows a countdown to its reset, an overloaded API shows which retry it is on, and sign-in, billing and account errors become a plain note.
- In the message box, `@` picks a file, `!` runs a shell command and sends its output, and `#` adds a line to the folder's `CLAUDE.md`.
- Icon buttons wipe into their new state, such as copy into a check.
- Checkboxes and switches animate: the fill springs out, the tick wipes in, and switch knobs spring across.
- The copy button is the same size on every message and fades in and out as you hover.
- A few white motes of stardust trail the pointer.

## [0.1.5] - 2026-12-07

- Thinking blocks fold to one line. Click one to show or hide it.
- The agent card shows TodoWrite and Task progress as a live checklist, and the current step shimmers.
- Hover a message to copy all of it, or export the transcript to Markdown in Downloads. The copy and export buttons turn into a check or a cross, and export is hidden when there is no transcript.
- The chat says when a hook blocked or changed a tool call.
- `Esc` stops a running turn, and `Ctrl+Enter` queues a message until the agent is idle.
- Notices in the chat fade after 3 seconds.
- The tray menu no longer has the setting toggles, which are now in the Settings card.
- Fixed: long lines in a message no longer run under the copy button.

## [0.1.4] - 2026-12-07

- Max in the effort menu has a warning icon, with a tooltip about the extra time and token use.
- Settings can set how long finished strands take to fade, from 5 minutes to never.
- Task notifications, slash commands and command output show in the chat as plain text.
- `Up` and `Down` in the message box recall prompts sent earlier.
- Fixed: the pin draws its outline over the fill so the needle shows, and fades between pinned and unpinned.

## [0.1.3] - 2026-12-07

- The slash command list shows skills, plugins and built-in commands before any agent starts, by name, with each description as a tooltip.
- `Alt+M`, `Alt+E` and `Alt+P` cycle the model, effort and permission mode. While the chat of a running agent is focused, they change that agent mid-session.
- A gear at the end of the bottom bar, or `Ctrl+,`, opens a Settings card with the tray toggles and every hotkey, which you can rebind by clicking its row and pressing new keys. The `[hotkeys]` table in config.toml can set them too.
- A Diff tab (`Ctrl+4`) shows every Edit and Write as a unified or side-by-side diff. A pending Edit or Write opens there with Accept and Reject on each hunk, and Allow sends only the accepted hunks.
- Plans and questions from an agent appear as cards in the chat: approve a plan or keep planning with feedback, and answer questions with option buttons, checkboxes or your own text.

## [0.1.2] - 2026-12-06

- Glass panels bend the scene at their edges and have a lit rim, with a darker, less frosted body.
- A beam of light runs round the border of an open chat while its agent is working.
- Allow and Deny are icon buttons in grey. Allow has a frost blue highlight on its outline that slides toward the cursor. Their tooltips show the shortcuts.
- The bottom bar uses the same serif font as the titles.
- A pinned chat shows a filled frost blue pin instead of a highlighted button.
- Scrolling glides further in message history, and the prompt field now eases when scrolled with the wheel.
- `--demo` starts Nova with placeholder agents instead of your real sessions, for screenshots and recordings.

## [0.1.1] - 2026-12-06

- Agent messages are drawn from their Markdown: headings, bold, italic, lists, tables and inline code. Code blocks get their own card with a copy button, and LaTeX maths is shown as one line of Unicode.
- `Ctrl+Alt+N` shows or hides Nova from anywhere in Windows.
- `Ctrl+P` pins or unpins the chat you are typing in.
- The status icon, the pin and the chevron of a chat show a tooltip.
- While files are held over the window, a dashed box marks the chat they will land in. With no chat open, the prompt bar opens for them.
- The tray menu has a Notifications item that turns toasts and the taskbar flash on or off.
- Launch at login now starts Nova in the tray instead of opening the window. `--hidden` does the same from a command line.
- The tray icon and the app icon fill more of their space.
- Your own messages are frost blue instead of pale orange.
- Nova uses much less of the computer: frames are paced at 60 fps while agents work (the swap chain was drawing over 400 a second), and the GPU keeps smaller memory blocks. Measured on a Radeon 890M with 8 working strands: GPU 83% to 11%, CPU 2.9% to 0.3%, memory 291 MB to 191 MB.
- Fixed: after a double click selects a word, dragging now extends the selection word by word.
- Fixed: with the cursor over the nucleus, strands no longer bend away from it at the root.

## [0.1.0] - 2026-12-06

First release.

- Agents as strands around a nucleus: colour by model, length by context, subagents branch off, folders cluster with labels, finished strands fade over 10 minutes.
- Launch agents from the prompt bar with a folder, model, effort and permission mode; message, inspect and answer permissions from a strand.
- External Claude Code sessions appear as strands and can be resumed once idle.
- Frameless window, tray icon (close hides to the tray), toasts and taskbar flash for permission requests and finished turns.
- Keyboard navigation (Tab through strands, F6 into the bottom bar) and an AccessKit tree for screen readers.
- Spawned `claude` processes end with Nova, even after a crash.
- Chats can be pinned: a pinned chat stays open beside the ones you open next, each with its own draft.
- Chats close with an animation, history tabs slide when switched, and each tab is one continuous card.
- Files show added lines in frost blue and removed lines in pale orange.
- Strand labels show the status as an icon and dim as the strand fades; titles use the serif font, everything else the sans font.
- Strands bend smoothly and further around the cursor. The hover card shows the latest message and leaves sooner.
- Message box: scrolls past six lines, `Shift+Enter` continues a bullet list, double-click selects a word in a card.
- Tray: starburst icon, menu follows the Windows theme, check for and install updates, auto update, launch at login, hover tooltips on or off.
- Context use turns frost blue past 40%, pale orange past 60% and red past 80%; tool names are tinted in the tool list.
- Each chat shows context, tool calls, model, effort and lines changed above the message box.
- A message to a session that is busy elsewhere is queued and sent once it is idle. Clicking a strand's label opens it.
- Drop files on the window, or paste copied files or a screenshot, to add their paths to the message box.
- Drag the edges of a chat to resize it.
- 5h and 7d usage turn frost blue past 60%, pale orange past 75% and red past 90%.
- Context use is measured against the 1M window on Fable, Mythos and Opus.
- The working ripple in the Messages card is frost blue.
