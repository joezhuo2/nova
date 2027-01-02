# Nova app map

Which source file draws each visible part of the screen. All paths are under `src/`.

How to use: find the surface below, then the region row, then open the file and jump to the `fn`. Search `fn name(` inside the file; never scroll the big files.

Orientation: `ui/bar.rs` holds `Shell` (its state, `View`, `Action`, `Panel`) and `Shell::build`, the per-frame entry; it calls `chrome`, `bar`, `Sessions::build`, `panel` (once per open chat or card), the menus, then `inspect::labels`. The rest of what `Shell` draws is in a file of its own beside it:

| File in `ui/` | What it holds |
|---|---|
| `bottom_bar.rs`, `picks.rs`, `usage_rings.rs` | The bottom bar and its menus, what the pickers list, the usage rings |
| `panel.rs` | One open chat or card: header, tabs, message box, file, terminal and voice |
| `panes.rs` | Where panels sit: docks, splits, side areas, the welcome dialog |
| `chat_menus.rs`, `palette.rs`, `find.rs` | A chat's menus (more, git, rewind, diff), Ctrl+K, search in chats and for files |
| `settings.rs`, `*_rows.rs` | Settings rows, colour picker and accounts; one file per larger group of rows |
| `*_card.rs` | One file per card |
| `drafts.rs`, `undo.rs` | Saved message drafts; rewinding a turn |
| `controls.rs`, `icons.rs` | Shared controls and key handling; icon glyphs |

`main.rs` holds `State` and the event loop. What the window does is in `app/`, one file per topic: `launch.rs` starts agents, `send.rs` sends to them, `poll.rs` takes their events, `act.rs` runs what the UI asks for, `frame.rs` draws, `pointer.rs` takes the mouse, `notify.rs` raises alerts.

---

## 1. Main window overall (back to front)

```
+--------------------------------------------------------------+
| [A caption strip / drag area]              [B min max close] |
| [C sessions card]                                            |
|        [D space scene: stars, strands, nucleus]              |
|             [E tip labels]    [F hover card]                 |
|                [G chat / settings / tool cards]              |
|                  [H empty-scene hint]                        |
| [I bottom bar: list | rings | folder model effort mode | ..] |
+--------------------------------------------------------------+
```

| Region | What you see | File | fn/struct |
|---|---|---|---|
| A | Top strip that drags the window (height `CAPTION`) | `main.rs`, `app/pointer.rs` | `DRAG_STRIP`, `fn pointer`, `fn button` |
| B | Minimise / maximise / close buttons, top-right | `ui/bar.rs` | `fn chrome` |
| B sign | Eye with a line through it, left of the window buttons, only while privacy mode hides; tooltip says why, a click opens its setting | `ui/privacy_ui.rs` | `fn privacy_sign` (`chrome:privacy`), `Shell::guard` |
| everywhere | Stand-ins for names, paths, accounts and keys in all drawn text, tooltips, notifications and screen reader labels while privacy mode hides | `privacy.rs`, `config.rs`, `ui/mod.rs`, `platform/sharing.rs` | `fn chat`, `fn project`, `fn folder` and the like (a name drawn as such), `fn shown` (names in sentences), `fn read` (message text), `fn grid` (terminal), `fn held` (a draft put back); `Shell::names`; `fn folder_shown`; `Ui::cached`, `Ui::describe`, `Ui::prose`; `fn watch_sharing` |
| C | Sessions list card | `ui/sessions.rs` | `Sessions::build` (see 5) |
| D | Space scene | `scene/render.rs`, `scene/scene.wgsl` | see 2 |
| E | Strand tip labels | `ui/inspect.rs` | `fn labels` |
| F | Hover card on a strand | `ui/inspect.rs` | `fn card` |
| G | Chat and cards | `ui/bar.rs`, `ui/panel.rs` | `fn panel` (see 4) |
| H | "Click the nucleus to start" hint | `ui/bar.rs` | `Shell::build` (the `v.nucleus` block at its end) |
| I | Bottom bar | `ui/bottom_bar.rs` | `fn bar` (see 3) |

Frame order: `app/frame.rs` `fn frame` runs `scene.update`, `ui.begin`, `shell.build`, `renderer.render`, `ui.end`.

### 1b. Console layout (`layout = "console"`)

The same `Shell` draws both layouts. `Shell::console_t` runs 0 to 1 over `SLOW` when the layout switches and `ui.flat` is its eased value: every rect below is the Orbit rect moved toward its Console berth by that amount, so cards travel while the scene fades under `Ui::ground`.

```
+--------------------------------------------------------------+
| [J list toggle]   caption strip            [B min max close] |
| [C sessions,   | [K chat pane] [K chat pane] | [M side card] |
|  docked left]  | [K chat pane] [K chat pane] |               |
|                |  each pane ends with its own stats row      |
|                |   [I bottom bar, flat ... L pencil, mic]    |
+--------------------------------------------------------------+
```

| Region | What you see | File | fn/struct |
|---|---|---|---|
| ground | Flat warm grey over the whole window; the scene, bloom and glass are not drawn | `ui/mod.rs`, `scene/render.rs`, `ui/ui.wgsl` | `Ui::ground`, `GROUND`, `render(.., flat)`, `FLAT_TILE`, `FLAT_POPUP` |
| colours | Every interface colour by its role; a test fails on a colour literal anywhere else in `src/ui` | `ui/theme.rs` | `ACTION`, `HERE`, `TEXT`, `DIM`, `FAINT`, `fn veil`, `fn blend` |
| light theme | Every colour of the window turned over to warm paper; a soft circle opens the new look from the click over a picture of the old one | `ui/tint.rs`, `ui/render.rs`, `ui/ui.wgsl`, `ui/bar.rs`, `scene/render.rs` | `Ui::lighten`, `Quad::lighten`, `Ui::raw` (keeps a quad's colour), `Ui::swatch`, `Ui::shadow`, `Ui::reveal`, `UiRenderer::snapshot`; `Shell::turn` (`lit`, `turning`, `wipe`), `Config::light` |
| zoom | Everything in Console larger or smaller, capped so the layout still fits the window | `ui/bar.rs`, `main.rs` | `Shell::zoom_for`, `fn set_zoom`, `LEAST_ROOM`; `Config::set_zoom` |
| J | Button that hides or shows the session list, then Previous chat, Next chat and Reopen the chat closed last, dim with nowhere to go | `ui/bar.rs`, `ui/panes.rs` | `fn chrome` (`chrome:sidebar`, `chrome:back`, `chrome:forward`, `chrome:reopen`), `fn pages`, `fn page`, `fn reopen`; `trail`, `shut` kept in `fn settle` |
| C | Session list as a card down the left edge, from the caption strip to the bottom of the window: folder groups with names in semibold and the chats indented under them (drag a folder row to reorder, right-click it for New chat here, Open the folder, Copy its path, Fold, Move up and Move down), 5 chats each then "Show N more", subagents folded into "Show N subagents", a `+` at the right end of each folder row for a new chat in that folder. Every saved session is listed: one that is not in the scene is a row with its age that opens on a click, chats that agents started in folders of their own sit under the session that started them in a folded "work · 3 chats" row, those with no known parent share a "Temporary folders" group at the end, and chats in a build folder or a removed `repo-name` worktree sit in the repo's group. The scan starts at launch in either layout and rows come in as each project folder is read, with a "Loading past sessions…" row until the first scan ends | `ui/sessions.rs`, `agents/import.rs` | `Sessions::build` (`docked`, `nested`, `Row::Group` with `add`, `Row::Old`, `Sessions::fresh`, `Sessions::import`; `folds` and `grow` shrink and grow the rows of a folding group, "Show N more" and "Show N subagents"), `fn grouped` (`rest`, `cap`, `order`), `fn reorder`, `Sessions::group_press`, `group_drag`, `group_menu`, `Config::folder_order`, `Row::Folder`, `Sessions::settle`, `ui/nest.rs` (`fn nest` decides which folders are real, which join their repo through `config::owner_of`, and who the parent is, `fn arrange`), `fn rows` (`fold`), `DOCK_ROWS`; `import::every` (`Growing`), `fn kept` |
| K | Open chats as tiles in a grid of up to 3 columns by 2 rows | `ui/panes.rs`, `ui/bar.rs` | `fn dock` (cells into `berths`), `fn settle` (which chat sits where), `fn place`, `Berth`, `Panel::dock_t` |
| K drag | A chat dragged from the list, a folder row's `+`, or an open pane dragged by its title: chip under the cursor and a ghost card, an empty outlined tile, in the slot a dragged chat will take; the open panes slide aside for it | `ui/panes.rs`, `ui/bar.rs`, `ui/sessions.rs` | `fn dock` (`lay`, `Shell::lift`, `Shell::aimed`, `ghost`, `shift`), `fn moved`, `fn split` (`ghost_at`), `fn zone_at`, `Panel::seat`; `Sessions::drag`, `dropped`, `plus` |
| K new chat | The empty pane a dropped `+` makes: folder title, cross, greeting when it fits, and its own message box with the microphone; it becomes the chat on send | `ui/bar.rs`, `ui/panes.rs`, `ui/panel.rs` | `FRESH`, `Panel::slotted`, `Panel::spot`; `fn split`, `fn settle`, `fn panel` (`own`) |
| sashes | The gaps beside the session list, between panes, beside the side column and between its cards drag to resize; a pale line shows in the gap under the cursor | `ui/panes.rs`, `ui/bar.rs` | `fn dock` (`sashes`, `Shell::sash`, `widths`, `shares`) |
| K outline | Blue outline on the pane the message box writes to, when more than one is open | `ui/bar.rs`, `ui/panel.rs` | `fn panel` (`ui.outline`) |
| K stats | Each pane's stats row, the last row inside the pane; rest on the tool count for a count per tool (`fn tool_table`) | `ui/bar.rs`, `ui/panel.rs`, `ui/inspect.rs` | `fn panel` (`brow`), `fn stats` |
| L | Message box of the pane in use, inside the bar: a pencil icon and a microphone button at the bar's right end while closed; open, the bar's other items fade out and the pill widens into the field with the microphone and an orange send button at its right end, growing upward for more lines and attachments. A subagent's pane writes through its main agent | `ui/bottom_bar.rs`, `ui/bar.rs`, `ui/panel.rs`, `ui/panes.rs` | `fn bar` (`compose`, `tail`, `shape`, `Shell::field`), `fn panel` (`field`, `crown`, `fade`, `hidden`, `sub`), `fn dock` (closes it on a press elsewhere), `Shell::low_h`, `field_h` |
| M | Right column for the cards that work beside a chat; it reaches the bottom of the window when the bar fits between it and the session list, and ends above the bar otherwise. Up to three cards stand one above the other, as many as keep 220 px each, with gaps that drag; when a card closes the others glide into its room, and a card that takes another's place fades in on a tile that stays | `ui/bar.rs`, `ui/panes.rs`, `ui/sessions.rs` | `Panel::side`, `SIDE_KINDS`, `fn dock` (`self.column`, `drop`, `swap`, `stack_cells`), `fn stack_sides`, `fn trim_sides`, `fn side_cell`; `Sessions::sides`, `keep_sides` |
| I | The bar as one outlined pill, centred in the space between the session list and the right column | `ui/bottom_bar.rs`, `ui/bar.rs` | `fn bar` (`ui.outline`, `Shell::span`, `bar_total`) |
| dialogs | The other cards float over a dimmed window | `ui/bar.rs` | `Shell::build` (the fill before `self.panel`) |
| greeting | One of a few short greetings over the centred prompt (its own for a new coordinator, whose prompt has a folder icon and "New coordinator of X" in the header: `Panel::lead`, `fn open_lead`), alone in the main area: open panes are hidden while the prompt is up | `ui/bar.rs`, `ui/panel.rs` | `GREETINGS`, `Panel::greeting`; `fn panel` (`greets`, `seen`), `Shell::veil` |
| reading column | Messages keep to 760 px in the middle of a wide pane | `ui/inspect.rs` | `fn history` (`READING`) |
| layout choice | "Choose a layout" dialog on a new install: three drawn preview tiles and Continue, over everything | `ui/panes.rs`, `config.rs` | `fn welcome`, `Config::first_run` |

---

### 1c. Vault layout (`layout = "vault"`)

The scene shows the notes of the long-term notes folder in place of the agents. `Sky::t` runs 0 to 1 over `SLOW` on a switch: strands, nucleus and tip labels fade out as the stars fade in. The bottom bar is Vault's own; the session list and cards are Orbit's.

| Region | What you see | File | fn/struct |
|---|---|---|---|
| stars, lines | A star per note, a line per pair of linked folders | `scene/galaxy.rs`, `scene/render.rs`, `scene/scene.wgsl`, `atlas.rs` | `Galaxy`, `fn write_notes`, `vs_note`, `vs_link`; `atlas::ask`, `Places::settle` (where stars stand), `Sky::adopt` (size and colour), `Sky::aim` (glow), `Sky::watch` (blinks) |
| bottom bar | In place of the normal one (`fn bar` morphs into it): settings, the dropdowns Folder (with the notes folders when there are several, and Hide folders…), Tag, Date and All notes/New/Important, More, search; dimmed without notes | `ui/sky_view.rs`, `ui/bottom_bar.rs` | `fn vault_bar`, `fn vault_pill`, `fn sky_segs`, `fn sky_menu`, `fn gear_button`, `fn more_button` |
| search | The bottom bar turned into a field with the count and a clear button, after a click on search, `Ctrl+F` or typing; the search icon has an amber dot while a search is kept | `ui/sky_view.rs` | `fn sky_field`, `fn sky_keys`, `Sky::sort` |
| names | Note names above their stars when close, folder names when far, a ring on the star the keyboard is at | `ui/sky_view.rs` | `fn sky_names`, `fn sky_name_rect`, `Taken` |
| messages | A card in the middle: no folder, an empty one, unreadable notes, a folder that failed, every folder hidden, no note matching (Show every note); "Reading your notes…" while loading | `ui/sky_view.rs` | `fn sky_said`, `fn sky_message` |
| note | A click opens the Notes tab (see 4) | `ui/sky_view.rs` | `fn sky_open`, `Sky::star_at` |
| camera | Flights, zoom toward the pointer, one stand per layout | `main.rs`, `app/pointer.rs`, `scene/camera.rs` | `State::fly`, `Camera::look`, `zoom_at`, `Stand` |

## 2. Space scene

```
        . stars (lensed around cursor)
   strand --~~~~~~~~o  <- tip (label drawn by inspect::labels)
        \
         (nucleus)  <- orange core, bloom, post pass
   folder cluster label (faint)
```

| Region | What you see | File | fn/struct |
|---|---|---|---|
| Stars, strands, nucleus draw calls | GPU passes (scene, bloom, composite) | `scene/render.rs` | `fn render`, `fn pass`, `fn filaments`, `fn crowd` |
| Star, strand, nucleus shaders | Additive filaments, nucleus glow | `scene/scene.wgsl` | `vs_nucleus`, `fs_nucleus` |
| Bloom and tonemap | Post pass | `scene/post.wgsl` | whole file |
| Strand motion (spring, length, pulse) | Strand curve and drift | `scene/strand.rs` | `fn step`, `fn spring`, `fn length_for`, `fn point_at` |
| Strand colour, length from agent state | Model colour, folder direction, fade | `scene/live.rs` | `fn sync`, `fn model_color`, `fn folder_dir` |
| Camera orbit and zoom | Eased orbit, scroll zoom | `scene/camera.rs` | `fn orbit`, `fn zoom`, `fn projector` |
| Picking a strand | Cursor to strand hit | `scene/mod.rs` | `fn pick`, `fn tip_on_screen` |
| Scene tick | Per-frame update | `scene/mod.rs` | `fn update` |
| Fake agents for demos | Demo strands | `scene/fake.rs` | `fn spawn`, `fn tick` |
| Nucleus position and click | Where the nucleus sits on screen | `main.rs`, `app/pointer.rs` | `fn nucleus`, `fn over_nucleus` |
| Strand hover and click | Hover target and hover linger | `main.rs`, `app/pointer.rs` | `fn strand_at`, `fn update_hover`, `HOVER_LINGER` |
| Cursor lens on stars | Star shift around the pointer | `main.rs`, `app/pointer.rs` | `LENS_FOLLOW`, `LENS_FADE`; shader in `scene/scene.wgsl` |

---

## 3. Bottom bar (and its popups)

Vault has its own bar in this place, see 1c.

```
+--------------------------------------------------------------------------+
| [gear] [rings] | [folder] | [model] | [effort] | [mode] | [bolt] [role] [pins] [more] |
+--------------------------------------------------------------------------+
   ^ settings    ^ usage      ^ each opens a picker menu above      ^ More menu
```

| Region | What you see | File | fn/struct |
|---|---|---|---|
| Whole bar layout and widths | Glass pill along the bottom | `ui/bottom_bar.rs` | `fn bar` |
| Notice toast and the resume prompt | Small card at the top right, under the window buttons: icon, text and Undo, or Dismiss and Resume. Up to three stack with the older ones peeking out above the newest, and fan out under the pointer. Drawn after the cards; keeps left of an open preview; waits for the layout choice | `ui/toasts.rs` | `fn notices`, `fn hear_notice`, `fn draw` |
| Settings gear | Opens Settings | `ui/bottom_bar.rs` | `fn bar` (the `list` rect) |
| Pinned buttons (right of the specialization button, only as many as fit) | The More rows the user pinned; a click runs the row | `ui/bottom_bar.rs`, `ui/usage_rings.rs`, `config.rs` | `fn bar` (`pins`), `fn more_run`, `fn shows`; `Config::bar_pins` |
| Usage rings | 5h / 7d / provider rings | `ui/bar.rs`, `ui/usage_rings.rs` | `fn usage_rings`, `fn ring_sets`, `fn next_ring`, `fn ring_click` |
| Usage popover (hover rings) | Percent and reset times | `ui/bottom_bar.rs`, `ui/usage_rings.rs` | `fn bar`, `fn usage_lines`, `fn usage_text` |
| Forecast in the rings' tooltip | When a limit is full at this pace, or that it lasts until the reset | `ui/pace.rs` | `Pace::of`, `Pace::said` |
| Folder, Model, Effort, Mode segments | Four labelled segments | `ui/bottom_bar.rs`, `ui/picks.rs` | `fn bar` (the `segments` array), `enum Pick` |
| Picker menu (folder, model, effort, mode) | Dropdown opening above the segment; the model list ends with an Images and video group (`make.rs`) | `ui/bottom_bar.rs`, `ui/picks.rs`, `ui/bar.rs` | `fn bar_menus` (drawn after the cards), `Pick::makers`, `fn keep_for_menu`, `struct Picker` |
| Mode button (right of the segments) and menu | The icon of the mode that is on, else the last one used, else a bolt; fast, persistent, eco, feather and ultracode toggles for new agents; what is on is lit in blue; with a chat open, the lit icon turns its mode off for that chat; picking Ultracode shows an amber one-line warning notice | `ui/bottom_bar.rs`, `ui/bar.rs` | `fn bar`, `fn bar_menus` (`self.speed`, `ULTRA_TIP`, `ULTRA_WARN`, `Action::Unmode`), `Modes` in `modes.rs`; `fn unmode` in `app/send.rs` |
| Specialization button (right of the mode button) and menu | The icon of the open chat's specialization, or of the one the next new chat starts with, in blue, else a dim graduation cap; a row of icons like the mode menu: UI review, Bug hunt, Performance, Review, Security review, Ideas only, Ship, and Make coordinator (New coordinator with no chat open), which is dimmed with the reason when it cannot run | `ui/role_menu.rs`, `ui/bar.rs`, `ui/controls.rs`, `roles.rs`, `main.rs`, `app/send.rs`, `app/launch.rs` | `fn role_button`, `fn role_menu`, `fn seat_role`, `fn icon_menu`; `ROLES`, `fn note`, `fn typed`; `fn deliver_text`, `fn launch_as` |
| More button (hamburger, count badge while tasks run; the menu repeats the count on its Manage row) and menu | Two groups split by rules (`RULE` in `ui/mod.rs`), each row with a pin icon that puts it on the bar: session list, Library, Manage, Code, dashboard / release notes, updates, feedback, Report a bug, About Nova; Ctrl+K also lists every tab of the three groups | `ui/bottom_bar.rs` | `fn more_items`, `fn tab_items`, `fn bar_menus` (`self.more`); `Menu::pins` in `ui/mod.rs` |
| Import sessions (tab of the Code card) | Older Claude, Codex and Kiro sessions and the other providers' chats Nova kept, newest first; a click opens one, the icon button at the top right imports all a few per frame | `ui/import_card.rs`, `agents/import.rs`, `agents/watch.rs`, `main.rs` | `Shell::imports_card`, `fn toggle_imports`, `fn import_chunk`; `import::find`, `import::load`; `Watcher::want_at`; `Action::ImportSome` |
| Needs you pill (bell and count, right of More; hidden at 0 or when no room) | Agents waiting on a permission, question or plan; hover lists them, click or Alt+U cycles | `ui/bottom_bar.rs` | `fn needing`, `fn next_needing`, `fn bar` |
| Update and sign-in buttons | Extra icons at the bar's right end | `ui/bottom_bar.rs` | `fn bar` |
| Resume interrupted chats prompt (above the notice pill, after a crash) | Resume (Enter) and Dismiss (Esc); chats running at the crash start again in place | `ui/toasts.rs`, `main.rs`, `app/recover.rs`, `crash.rs` | `fn notices` (`self.resume_offer`), `Action::Interrupted`; `fn resume_interrupted`, `fn note_running`; `crash::begin` |
| Keyboard stops across the bar | Focus ring, arrow keys | `ui/bottom_bar.rs` | `fn bar_keys`, `bar_stops` |
| Colour dots in model rows | Per-model colour picker | `ui/settings.rs` | `fn color_picker`, `fn color_rows`, `fn set_strand_color` |

---

## 4. Chat card and the other cards (`Shell::panel`)

One `Panel` per open card; `fn panel` draws the shell (header, body, input) and calls a body function per kind. Which body is picked by the flags `settings`, `tasks`, `schedules`, `claude`, `connectors`, `setup`, `remotes`, `memory`, `skills`, `plugins`, `artifacts`, `cloud`, `history`, `doctor`, `notes`, `projects`, `workflows`, `rules`, `devices` on `struct Panel` (`fn card` tells whether one is set).

### 4a. Chat card (aimed at one agent)

```
+----------------------------------------------------------+
| [status] title / folder        [stop] [pin] [chevron]    |  header
| [< Files]  (only when a view other than Messages is open) |  back row
|----------------------------------------------------------|
|  message / tool / file / diff / terminal body            |
|----------------------------------------------------------|
| [ask or permission card: Allow / Deny / Always]          |
| [progress timeline: one dot per todo]                    |
| [stats row: context %, tokens, age, ~time left, CI, +x -y]|
| [held: text  Edit  Send now] [chips: pasted text, images]|
| > message box ............................  [mic]  [send] |
+----------------------------------------------------------+
```

| Region | What you see | File | fn/struct |
|---|---|---|---|
| Card frame, drag, resize, collapse | Position, size, edge resize, open and close animation | `ui/bar.rs`, `ui/panel.rs`, `ui/controls.rs` | `fn panel`, `fn edge_at`, `struct Panel` |
| Working border (Orbit) | A light in the model's strand colour runs round the card while its agent works; two violet lights half a turn apart for an ultracode chat | `ui/bar.rs`, `ui/panel.rs`, `ui/mod.rs`, `ui/ui.wgsl` | `fn panel` (`p.beam`), `Ui::beam` |
| Focus mode (Alt+O, Esc or Alt+O again leaves) | The chat fills the window above the bar; the scene fades to black and stops rendering, the session list, tip labels and other cards hide; the card's size and place come back after | `ui/bar.rs`, `ui/panel.rs`, `main.rs`, `app/frame.rs`, `app/window.rs`, `scene/render.rs` | `struct Zoom`, `fn toggle_zoom`, `fn zoom_step`, `fn unzoom`, `fn panel` (`zoom`); `Shell::zoomed` in `fn frame`; `show` in `fn render` |
| Header row (mode icon, specialization icon, title, status icon, stop) | The icons show only while one is on, each with a tooltip; then agent name, status, stop button | `ui/bar.rs`, `ui/panel.rs`, `ui/role_menu.rs` | `fn panel` (agent branch; `head-mode`, `head-role`), `fn worn`, `inspect::icon_button` in `ui/inspect.rs` |
| Pin and chevron buttons | Top-right of every card | `ui/panel.rs` | `fn header_buttons` |
| Held message row (above the message box) | A message sent with Enter while the agent works waits in Nova: "Held until this turn ends: …" with Edit (back into the box) and Send now; it is sent when the turn ends. While Nova still reads a long chat it says "Held until this long chat is read: …" with Edit alone | `ui/panel.rs`, `ui/bar.rs`, `agents/relay.rs` | `fn strip` (`held`), `Shell::queued`; `relay::enqueue`, `relay::dequeue` |
| Back row (Orbit) and tab row (Console) | An Orbit card shows Messages with no tabs; its other views open from the "..." menu and get a back button with the view's name. Console keeps the tabs, narrowed to fit. Views: Messages, Tool calls (only with "Tool calls in the Messages tab" off), Files, Diff, Terminal, Context (only for a chat whose task has a subagent, with shared memory on), Team or Workflow | `ui/inspect.rs` | `const TABS`, `fn tabs`, `CONTEXT_TAB`; drawn in `fn tab_strip` in `ui/panel.rs` |
| Messages and Tool calls lists | Bubbles, pictures of sent images, tool rows, rewind hover; a prompt the model has not taken yet is dimmed; a long prompt is cut to 8 lines over Show more | `ui/inspect.rs`, `ui/media.rs` | `fn history` (`cuts`, `prompt:N`), `fn tile`; `Message::unread`, `AgentEvent::Read` in `agents/mod.rs` |
| Pinned messages | Up to three lines at the top of Messages, each with a pin icon and a cross; the pin button shows with Copy on a hovered message | `ui/panel.rs`, `ui/inspect.rs`, `config.rs` | `fn pinned_strip`, `Config::pin_message` |
| Activity line (last row of Messages while the chat works) | The thinking orb, what the agent is doing (starting Claude, sending your prompt, running hooks, waiting for the model, thinking with its token count, writing, running a tool) and the seconds since the turn began. A light sweeps over the words, and a new step slides in from below | `ui/anim.rs` (`fn thinking`), `ui/inspect.rs`, `agents/parse.rs`, `main.rs`, `app/send.rs`, `app/launch.rs` | `fn history` (`busy`, `tail`), `fn activity`; `AgentEvent::Doing`, `Agent::doing`; `fn said`, `fn starting` |
| Fold line between messages | "2 thoughts, 5 tool calls, 1 file change" with a caret above what happened between two messages (thinking, hook notes, calls, file changes, pictures, documents); a click hides or shows it all, the line stays in place, and compaction lines stay visible. Absent for a single item, unless Settings > Behaviour > Expand thoughts, tool calls and hook notes is off: then every stretch starts folded | `ui/inspect.rs` | `fn stretch_head`, `struct Stretch`, the `stretches` loop in `fn history`; `Ui::hold` |
| Line from Nova, a subagent, another chat or a background task | A row like a tool call on the same connecting line, its name saying who wrote it; a click shows the whole text | `ui/inspect.rs`, `agents/relay.rs` | `fn tuck`, `relay::by` |
| Tool calls under a message (on by default) | The last three calls after that message behind a thin line, "N earlier tool calls" above them; a click on a cut row shows all of it, with a cut tool name on lines of its own above its text | `ui/inspect.rs` | `fn tool_run`; `Step::after` in `agents/mod.rs`; `Config::tools_in_messages` |
| File changes under a message | Rows like the tool calls with the file name and `+x −y`, the path in the tooltip; a click opens the file at the changed line, and closing it returns to the messages | `ui/inspect.rs`, `ui/bar.rs`, `ui/picks.rs`, `ui/editor.rs`, `agents/mod.rs` | `fn tool_runs`, `fn tool_run`; `Ui::goto`, `Panel::goto`, `Panel::back`; `FileView::at`; `Step::change`, `struct Change` |
| Changed-files list (rest on `+x −y` or the file count in the stats row) | One row per file with its counts, six at a time, scrolls; a click opens the file | `ui/files_card.rs` | `struct FilesCard`, `fn changed_files`, `fn files_card` |
| Message text rendering | Markdown, code, links (a web link opens in the chat's preview, `Ui::inside`, `preview::takes`), file refs; a drag across table cells selects them | `ui/markdown.rs` | `fn markdown`, `fn lay`, `fn rich`, `fn code`, `fn table_select` |
| Reply button and message menu | With text of an agent's message selected, a small Reply button under the end of the selection (above it, beside it or in the lower right corner when there is no room); a right click on the messages opens Reply and Copy | `ui/quote.rs`, `ui/bar.rs`, `ui/chat_menus.rs` | `Messages::finish`, `Messages::spot`; `fn quote_menu` |
| Quote in a sent message | The quoted text behind a bar above your words, cut to 4 lines over Show more | `ui/quote.rs`, `ui/inspect.rs` | `quote::sent`, `quote::split`, `fn show_more` |
| Command run under a code block | The Run button's small terminal: a row with the command, its state, stop or run again, open in the Terminal tab and close, then the output; it takes the keyboard after a click | `ui/run_box.rs`, `ui/term_view.rs`, `term.rs`, `ui/settings.rs`, `ui/panel.rs` | `RunBox`, `fn open_run`, `fn tend_runs`, `fn run_at`, `fn draw_run`; `fn paint`, `fn typed`; `Term::once`; `fn run_events` |
| Code colouring | Syntax tones | `ui/syntax.rs` | `fn spans`, `fn color` |
| Maths and diagrams in messages | LaTeX, mermaid | `ui/math.rs`, `ui/diagram.rs` | `fn render` in each |
| Image attachments and thumbnails | Pasted or linked images | `ui/media.rs`, `ui/mod.rs` | `struct Media`, `fn thumbnail`, `Ui::image` |
| Files tab | File tree and file list. Files that subagents or a coordinator's threads changed are in it with a fork icon (`SHARED`) and their names in the tooltip, as in the Diff tab, the changed files card and the stats line | `ui/panel.rs`, `ui/inspect.rs`, `agents/mod.rs` | `fn file_tab`, `fn file_tree`; `Store::touched`, `struct Touched` |
| File viewer and editor | Open file beside list, edit and save; a Markdown file opens as its rendered preview, with an icon-only Preview and Source navbar in the header | `ui/editor.rs` | `fn draw`, `struct FileView`; hooked by `fn show_file` in `ui/panel.rs`, `ui/bottom_bar.rs` |
| Diff tab | Hunks, accept toggles, line comments, file list | `ui/inspect.rs` | `fn diffs`, `struct Diffs`, `enum DiffPick` |
| Diff header chips and menus | Source, mode, base, head, commit chips | `ui/chat_menus.rs`, `ui/bar.rs` | `fn diff_chips`, `fn diff_menu`, `enum Chip` |
| Terminal tab | Embedded terminal output; the shell comes from Settings > General > Terminal shell | `ui/panel.rs`, `ui/settings.rs`, `ui/term_view.rs`, `term.rs` | `fn terminal`; `fn paint` in `term_view.rs`, shared with the run box; `term.rs` holds the pty and `fn shells`, `fn chosen` |
| Preview side area (Ctrl+6, the globe in the chat's header) | The right part of a chat's card, beside the messages or any other view, behind a divider that drags; an Orbit card grows for it, and a card too narrow for both shows the page alone. A row of tabs with "+" and an eye button that shares the tab on screen with the agent (the agent's own tab has a dot and "Agent"), then back, reload, address field, open in browser, close, then a live Edge WebView2 page drawn above Nova's own drawing; it hides while a menu, tooltip or card overlaps it. For an HTML file a Source / Rendered choice sits in the row. A file link in a message opens here, with Markdown and code made into a page | `ui/preview_tab.rs`, `preview.rs`, `preview.js`, `ui/mod.rs` | `fn strip`, `fn tab`; `Shell::aside`, `fn sash_line`, `Shell::divide` and `solo` / `split` in `fn panel` (`ui/panel.rs`, `ui/bar.rs`, `ui/panes.rs`, `ui/bottom_bar.rs`), `Config::preview_share`; `struct Previews`, `Page`, `Tab`, `Page::open`, `fn rouse` (paused and dropped tabs), `fn place`, `fn tools`, `fn cards` and `fn decided` (the cards that ask for a website, `sites.rs`), `mod win`; `preview.js` reads, clicks and fills the page for agents; `Ui::native`, `Ui::covered`; `artifacts::convert`, `Ui::preview` set in `bar.rs` |
| Mark-up mode of the preview (Alt+A, the comment icon left of "open in browser", Windows) | Drawn inside the page, not by Nova: an outline and a small tag on the element under the pointer, a note box at the element after a click, and a numbered pin per note. Each note is also a numbered chip with a cross in the chat's message box, in a row that scrolls sideways above the text | `preview_mark.js`, `preview_source.js`, `preview.rs`, `marks.rs`, `ui/marks.rs`, `ui/preview_tab.rs` | `Tab::mark`, `Tab::pin`, `Page::marks`, `win::listen`, `win::heard`; `struct Mark`, `marks::join` (what the agent gets), `marks::shown` (what the sent message shows); `fn chips`, `Panel::marks` in `ui/bar.rs`, `ui/bottom_bar.rs` |
| Draft card | A text the agent wrote for the user to post, in the messages: "Draft" (then "Draft, edited", "Inserted, not sent" or why it failed), Copy, Insert (Windows), and the text, which edits in place on a click | `ui/draft_card.rs`, `ui/inspect.rs`, `preview.rs`, `preview.js`, `preview_watch.js` | `fn card`, `fn height`, `struct Drafts`, `Ui::drafting`; drawn from `fn history`; `preview::draft` (the `preview_draft` tool), `Previews::insert`, `insert` in `preview.js`; `preview_watch.js` remembers the last clicked box |
| Chrome view (the Preview / Chrome switch at the top of the side area) | Only in a chat that used Claude in Chrome, its subagents included: the site, what the agent is doing there, Stop, close, and the newest picture a tool sent back; a click on the picture brings the Chrome window to the front. It opens by itself on the first use when the card has room for both | `ui/chrome_view.rs`, `agents/chrome.rs`, `ui/media.rs`, `platform.rs` | `fn switch`, `fn offer`, `Shell::chrome_side`, called from `Shell::aside` and `fn panel` (`ui/bar.rs`, `ui/panes.rs`, `ui/panel.rs`, `ui/bottom_bar.rs`); `struct Web`, `fn doing`, `fn page`; `AgentEvent::Browsing`, `AgentEvent::Browsed`, `Store::browsing`; `Ui::held`; `platform::raise_chrome` |
| Simulator view (macOS only, the Simulator side of the switch at the top of the side area) | The live screen of an iOS simulator with its name (a click lists the simulators, the started ones with a dot), Home, Stop and close; a click on the picture taps, a drag swipes. One that is off has Start. Without Xcode or AXe it says what to install, with Copy the command. It opens by itself the first time an agent uses a simulator, when the card has room for both | `ui/simulator_view.rs`, `simulator.rs`, `ui/chrome_view.rs`, `ui/media.rs` | `Shell::simulator_side`, `fn offer`, `struct Side`; `struct Simulators`, `fn work` (takes the pictures while the view is drawn), `fn run` and `fn tools` (the `simulator_*` tools), `fn touch`; `enum Show`, `fn switch`; `Ui::newest`; `Simulators::demo` is the `simulator:<png>` script step |
| File cards for documents the agent made | A card per docx, xlsx, pptx, pdf or html file, under the message that made it and in a strip at the top of the Files tab, with Preview, Open and Show in folder. A click on the card opens it in the preview beside the messages, or in its own app where Nova cannot show it. A page or Claude Doc published to claude.ai gets the same card with a globe and one Open button | `ui/artifacts.rs`, `artifacts.rs`, `ui/inspect.rs` | `fn card`, `fn choice`; `artifacts::cards`, `artifacts::convert`, `artifacts::published`; drawn from `fn history` and the Files list |
| Pictures a tool sent back (screenshots, image files read) | A row of up to four 96 px tiles under the message that made the call, or three and a "+N more" tile; a click enlarges one | `ui/inspect.rs`, `ui/media.rs`, `agents/attach.rs`, `agents/parse.rs` | `fn history` (`seen`, `shot_h`), `Ui::tile`; `attach::keep`, `attach::sweep`; `AgentEvent::Shot`, `Agent::shots` |
| Interactive page from an MCP server (Windows, Claude chats) | A line saying which server the page is from, then its page, under the tool call that made it: at most 760 px wide and 600 px high, a live Edge WebView2 drawn above Nova's own drawing, cut to the messages and hidden while anything covers it. What it asks a tool to do shows as the chat's usual permission card, marked "asked by the page in this chat" | `ui/app_view.rs`, `apps.rs`, `apps_shell.html`, `apps_page.js`, `ui/inspect.rs`, `main.rs`, `app/asks.rs` | `fn draw`, `fn height`, `Ui::slots`, `Ui::embeds`, drawn from `fn history`; `struct Apps`, `Apps::place`, `fn policy`, `fn heard`, `fn callable`, `mod win`; `fn ask_pages`, `fn page_asks` |
| Context tab (Ctrl+7) | The task's shared memory files in `.nova/context/<task>` (goal, decisions, facts, failed, tests, blockers; in a Nova project, facts, failed and blockers come from `.nova/context/project`) in the Memory card's list and editor; the first line totals how often entries were shown and read, and a file's preview says it after each entry; a save stamps changed lines as the user's and keeps what agents wrote meanwhile | `ui/context_tab.rs`, `ui/memory_card.rs`, `context.rs` | `Shell::context_tab`, `Shell::file_list`, `context::by_human`, `context::recount`; `Store::orchestrated` in `agents/mod.rs` |
| Team / Workflow tab | Subagent runs and mail; an ultracode chat's "Ultracode" run with the phases Plan, Fan out, Verify and Merge, each worker's state, and "n of m done" on a phase in progress | `ui/inspect.rs`, `agents/mod.rs` | `fn team`; `Store::lead_run`, `Store::lead_runs` |
| Question and plan cards | Ask-user questions, plan approval | `ui/ask.rs` | `fn card`, `fn height`, `fn is_card` |
| Permission card (Deny, Always allow, Allow, as named buttons with their keys) | Under the body in a chat and in the hover card: the tool and what it is for, the command in a code box, the rule Always allow would add; a request a Nova permission rule decides never shows it: an allow marks its tool row "allowed by the Nova rule ...", a deny leaves a "Denied by the Nova rule ..." line in Messages; Always allow also saves a Nova rule for the folder | `ui/inspect.rs`, `main.rs`, `app/poll.rs`, `app/asks.rs`, `rules.rs` | `fn permission`, `fn history`; `fn pump`, `fn ruled`, `fn respond`; `rules::screen`, `rules::keep` |
| Message box | Text input with caret, selection, vim keys, then the microphone and an orange send button that does what Enter does, dim while there is nothing to send; in a subagent's card it sends through the main agent | `ui/input.rs`, `ui/bar.rs`, `ui/panel.rs`, `agents/relay.rs` | `fn input_field`, `fn field`, `struct TextInput`; `fn panel` (`sub`, `unable`, `send`, `Panel::send`); `relay::send`, `relay::able` |
| Folded paste and draft chips | `[pasted N lines]` chips | `ui/draft.rs` | `fn chips`, `fn fold`, `fn unfold` |
| Workflow rule chip (new-agent prompt header, left of effort and mode) | The rule that would pick the model, "Design: Opus 5.5"; click or Alt+W uses the bar's model for this prompt | `ui/workflows_card.rs`, `ui/bar.rs`, `ui/panel.rs` | `Shell::rule_chip`, called from `fn panel` (the new-agent header) |
| Quote chips (above the strip) | One row of chips with the first words of each quote and a cross, the text in the tooltip, then the numbered chips of the preview's notes in the same row; the wheel scrolls it when they do not fit | `ui/quote.rs` | `quote::chips` |
| Strip above the box | Queued note, editing-outside note, chips | `ui/panel.rs` | `fn strip` |
| Slash and `@` completion menu | Command list, file and subagent picks | `ui/bar.rs`, `ui/panel.rs`, `ui/find.rs` | `fn panel` (the `self.complete` menu), `fn matches`, `fn find_files` |
| Dictation and voice chat | Mic button with the listening orb; the message box shows what voice chat is doing (listening, waiting, reading aloud) and that speaking interrupts it | `ui/panel.rs`, `voice.rs` | `fn dictate`, `fn talk`, `enum Talk`; `voice::Dictation`, `voice::Speech` |
| Transcript search index (Ctrl+K, session list) | Hits from the index first, changed files refreshed on a pool after them; background warm-up | `agents/search.rs` | `fn search`, `fn warm`, `fn start` |
| In-chat find (Ctrl+F) | Search box over messages, older ones read from the transcript | `ui/find.rs`, `agents/search.rs` | `fn find_chat`, `fn earlier`, `fn finds`, `search::history` |
| Progress timeline | Sticky row of dots just above the stats row (Orbit and Console panes alike), one per todo of the agent's list: hollow gray pending, breathing white in progress, solid gray done, red failed, amber waiting; finished lists squeeze together. A hover shows the step in a tooltip, a click scrolls the messages to where it began, the small icon at the left folds the row away and back. After the todos come the goal's rounds, one dot each and one for the round now. Nothing when there are no todos and no goal | `ui/timeline.rs`, `ui/bar.rs`, `ui/panel.rs`, `ui/picks.rs`, `agents/mod.rs` | `fn draw`, `fn spread`, `fn items`, `fn dot`; `fn panel` (`track`, `Panel::timeline_off`, `Panel::jump`); `Todo::at`, `Agent::old_todos` |
| Goal row | One row above the progress timeline while the chat has a goal (`/goal CONDITION`): a flag that turns into a tick when it is met, the condition cut to fit, the state (Working with the round, Met, Needs you, Paused with the reason) and icon buttons Edit, Pause or Go on, and End. A hover shows the whole goal and its evidence or question. Edit puts `/goal ...` in the message box and stashes the draft there | `ui/goal_row.rs`, `goal.rs`, `ui/panel.rs`, `ui/bar.rs`, `main.rs`, `app/goals.rs` | `fn draw`, `fn state`; `struct Goal`, `Goal::next`, `fn tool`, `fn marked`; `fn panel` (`pursued`), `Shell::edit_goal`, `Shell::goals`; `fn advance`, `fn set_goal`, `fn send_goal` |
| Stats row | Context ring and %, tokens (tooltip: the chat's cost estimate, only with Settings > Behaviour > Cost estimate on and for models with a known price), time since the last message (tooltip: total time spent, and the agent's time left with Time estimates on), PR and CI; in the header instead when the window is under 520 logical px tall | `ui/inspect.rs` | `fn stats`, `fn ci_label`, `fn context_color`; `Store::left` in `agents/mod.rs`; `Shell::cost`, `cost.rs` (prices and transcript reader) |
| Context popup (click the ring in the stats row) | Ring split by category, a row for each part with its tokens, and what is left | `ui/context_card.rs` | `fn context_ring`, `fn context_card` |
| Error strip (failed chat) | Cause, Retry last message, Show log (opens the error log at the chat's entry, else reveals the transcript), in the permission row's slot; after a usage limit or the spend cap, up to two "Continue on <provider>" chips from the ranking in Settings > Providers. When the row has no room for the cause and its buttons, the buttons wrap onto lines under it and the strip grows | `ui/bar.rs`, `ui/panel.rs`, `crash.rs`, `ui/handoff_ui.rs` | `fn panel` (the `failed` closure), `crash::find`; `Shell::fixes`, `fn fix_spots`, `Shell::continue_on` |
| Collapsed-chat step line | Todo or last tool call | `ui/panel.rs` | `fn current_step`, `fn step` |
| Chat's "..." menu | Three groups with rules between them: the card's views; git and PR; handoff, remote control, Chrome (with Connect Chrome when no browser answered), export, folders and settings. A right click on a chat's row in the session list opens it at the pointer, with Review, Security review and Make coordinator, and without the views while the chat has no card | `ui/chat_menus.rs`, `ui/projects_card.rs`, `ui/sessions.rs` | `fn card_menu`, `fn card_items`, `fn card_run`, `fn pr_do`, `fn can_lead`; `Sessions::menu`, `Menu::free` |
| Handoff picker (the menu's Handoff row or Alt+G) | Where the fresh chat runs: models under provider headings, the chat's own model ticked, plan-locked models dimmed | `ui/handoff_ui.rs`, `main.rs`, `app/handoff.rs`, `agents/handoff.rs` | `Shell::handoff_menu`, `fn open_handoff`, `fn handoff_rows`; `fn handoff`, `fn carry`, `fn finish_handoff` |
| Git / PR menu | Commit, push, PR, review | `ui/chat_menus.rs` | `fn git_menu` |
| Rewind menu | Rewind to before a message | `ui/chat_menus.rs`, `ui/undo.rs` | `fn rewind_menu`, `fn undo_turn`, `fn turn_plan`, `fn write_turn`, `fn undone` |
| Orb on thinking rows | Animated thinking mark | `ui/orb.rs` | `fn orb`, `fn row_orb`, `fn loading` |

### 4b. Settings card (gear at the left end of the bar)

```
+-----------------------------------------------+
| Settings                        [pin] [v] [x] |
|-----------------------------------------------|
| General       | [ search                    ] |
| Visual        |  Subheading                   |
| New agents    |  row: label   switch / dropdown / key chip |
| Behaviour     |                               |
| Hotkeys       |                               |
| Accounts      |                               |
| Providers     |                               |
| Notifications |                               |
| Voice         |                               |
+-----------------------------------------------+
```

| Region | What you see | File | fn/struct |
|---|---|---|---|
| All tabs and rows | Switches, dropdowns, numbers, hotkey rebinding | `ui/bar.rs`, `ui/settings.rs` | `fn settings`, `SETTINGS_TABS` |
| Visual tab | Display, scene and bar (with Blinking stars and Star density), strands, strand colours | `ui/settings.rs`, `scene/scene.wgsl` | `fn setting_rows`; `Config::stars`, `vs_star` |
| Theme and Zoom rows (Visual, under Layout) | Theme dropdown (Dark, Light, Follow system) and zoom number for Console | `ui/bar.rs`, `ui/settings.rs`, `config.rs` | `THEME_ROW`, `NUMBERS[7]`, `fn setting_rows`; `THEMES` |
| Subheadings in every section | Small group names above the first row of each group; hidden while searching | `ui/settings.rs`, `ui/bar.rs` | `fn subheading`, `fn settings` |
| Section list on the left | One row per section with its icon, closer together in a low window; lines under the header and beside the list | `ui/controls.rs`, `ui/bar.rs` | `fn rail`, `fn rail_fit`, `fn split_lines`, `SETTINGS_TABS`, `SETTINGS_ICONS` |
| Settings search, above the rows | Matching rows from every section | `ui/controls.rs`, `ui/bar.rs`, `ui/settings.rs` | `fn search_bar`, `fn settings`, `fn setting_words` |
| Notifications tab | The switch for all notifications, then one per kind (dimmed while the first is off), subagents, agents you did not start, alert sound, full screen and quiet hours | `ui/bar.rs`, `ui/settings.rs`, `toast.rs`, `config.rs` | `TOGGLES`, `fn alert_row`, `fn alert_kind`; `enum Kind`; `Config::tells` |
| Privacy mode (General tab dropdown) | When sharing (Windows only), Always, Off, with a dim note on which programs are seen | `ui/bar.rs`, `ui/picks.rs`, `ui/privacy_ui.rs`, `privacy.rs`, `config.rs` | `struct SettingRows`; `ROW`, `SEES`, `fn tip`; `MODES`; `Config::privacy` |
| Let other local apps show and answer chats (General tab, Privacy) | Switch, off by default; its hover tip says what a connected program can do | `ui/bar.rs`, `channel.rs`, `main.rs`, `app/asks.rs`, `config.rs` | `CHANNEL_ROW`, `TOGGLES`; `struct Channel`; `fn share`; `Config::status_channel` |
| Terminal shell and Editor for file links (General tab dropdowns) | Shells and editors found on this machine; a file link opens at its line in the picked editor | `ui/bar.rs`, `ui/settings.rs`, `term.rs`, `ui/editor.rs` | `fn settings`; `fn shells`, `fn chosen` in `term.rs`; `fn editors`, `fn args`, `fn open_at` in `ui/editor.rs` |
| Voice tab (last section; not shown on macOS and Linux) | Microphone, Pause that ends a phrase, Reading voice, Reading speed, Reading volume and Try the voice; Windows only | `ui/voice_rows.rs`, `voice.rs`, `config.rs` | `ROWS`, `Shell::voice_row`, `Shell::voice_menu`; `Setup`, `fn list`, `fn look`; `Config::voice` |
| Accounts tab actions | Claude accounts, Change Claude plan (opens the browser), accounts folder | `ui/settings.rs`, `ui/bar.rs`, `ui/login_rows.rs` | `fn refresh_accounts`, `fn use_account`, `fn plan_page`; `Shell::account_row` |
| Provider logins (Accounts tab, one group per provider) | Main login, added logins with a sign-in chip (the plan name, API key, Signed in or Sign in) and ×, Add a login (orange plus at the right end, like every Add row here); "One login only" group for CLIs that cannot keep more | `ui/login_rows.rs`, `ui/controls.rs`, `accounts.rs`, `main.rs`, `app/handoff.rs`, `app/poll.rs` | `fn plan_words`, `fn add_row`, `Shell::login_rows`, `Shell::login_row`, `Shell::add_login`; `LOGINS`, `fn carry`, `fn states`; `fn sign_in`, `fn use_login` |
| Providers tab | Provider on/off, download | `ui/setup_card.rs`, `ui/bar.rs`, `ui/settings.rs` | `fn refresh_providers`, `fn settings` |
| Local models (Providers tab, after the providers) | One row per local model server (Ollama always, then added ones; ComfyUI and image servers too) with its model count or why it is not there; a click sets its key, × removes it; the last row takes an address | `ui/local_rows.rs`, `local.rs`, `main.rs`, `app/send.rs`, `app/poll.rs` | `Shell::local_row`, `Shell::add_server`; `refresh`, `ready`; `fn servers_answered` |
| When one runs out (Providers tab) | "Continue on another login when one runs out" and "Continue on another provider when one runs out" switches and the ranked provider and account list with move buttons; the switch-over itself runs in `app/handoff.rs` | `ui/handoff_ui.rs`, `ui/settings.rs`, `app/handoff.rs`, `agents/handoff.rs` | `Shell::limit_row`, `fn setting_rows`; `fn on_limit`, `fn took_over`; `ranked`, `next`, `by_itself`, `dest`; `Shell::moves_to` |
| Colour picker popup | Hue, saturation, value square | `ui/settings.rs` | `fn color_picker` |
| Switch and checkbox widgets | Animated toggles | `ui/anim.rs` | `fn switch`, `fn checkbox` |
| Voice control bar | Small dark bar at the bottom centre of the screen, over every app, with a coloured dot: listening, what it does, a question to answer with yes, done or why it stopped; clicks pass through it | `pill.rs`, `pilot.rs`, `habits.rs`, `computer.rs`, `app/window.rs` | `pill::say`, `Mood`; `Flight`, `fn gate`; `Habits`; `computer::control`; `TrayEvent::Pilot` |
| Computer use (Behaviour switch, off by default) | Tools a chat uses to see the main screen and act in other apps; no region of its own beyond the usual permission card and the "Esc twice" toast | `ui/bar.rs`, `computer.rs`, `calls.rs`, `main.rs`, `app/calls.rs`, `rules.rs` | `LAUNCH`; `computer::tools`, `computer::run`; `fn steer`; `TrayEvent::Escaped`; `Pattern::Computer` |
| Open Chrome when a chat needs it (New agents, under Claude in Chrome's group; off by default) | A switch: Nova opens Chrome when a chat calls a browser tool and no browser is connected | `ui/bar.rs`, `config.rs`, `agents/chrome.rs`, `main.rs` | `OPEN_CHROME_ROW`; `open_chrome`; `chrome::open_for`; `Store::needs_chrome` |
| Heavy commands at once (New agents, Limits and prompt) | How many heavy commands all chats on this PC run together (number, default 2) | `ui/bar.rs`, `config.rs` | `NUMBERS`; `heavy_places` |
| End idle chats after, CPU limit for agents (New agents, last rows of Limits and prompt; the CPU limit on Windows only) | Minutes until an idle chat's agent is closed (number, default 5); most processor for all agents together (percent, default no limit) | `ui/bar.rs`, `config.rs`, `main.rs`, `app/launch.rs`, `platform/windows.rs` | `NUMBERS`; `idle_end`, `cpu_limit`; `fn may_end`, `fn end_idle`; `fn limit_cpu` |
| Ultracode rows (New agents, under "Ultracode" after Limits and prompt) | Run size (number, default 10) and Auto ultracode (switch, off by default) | `ui/bar.rs`, `ui/settings.rs`, `config.rs` | `NUMBERS[6]`, `AUTO_ULTRA_ROW`, `fn settings` (rows `limits + 6` and `limits + 7`); `run_size`, `auto_ultracode` |
| Compact at 40% of a 1M context (Behaviour switch) | Shows what Claude Code will do, with where that comes from in dim text by the switch, until a click makes it Nova's own choice; other CLIs follow the same share | `ui/bar.rs`, `ui/settings.rs`, `agents/compact.rs`, `agents/acp.rs` | `COMPACT_ROW`, `fn own_compaction`; `fn own`, `fn early`, `fn env_for`; `fn squeeze` |
| Remote control rows (last group of New agents) | Remote control on by default (switch), then while on the folders dropdown (All folders, Only these, All except these) with the folder list and "Add a folder to this list…"; Dispatch from phone (switch with its state in dim text), then while on Dispatch into (This folder, All projects) | `ui/remote_rows.rs`, `config.rs`, `main.rs`, `app/remote.rs`, `dispatch.rs` | `fn remote_rows`, `fn remote_row`, `fn dispatch_words`; `fn remote_in`, `fn covers`; `fn remote_by_default`; `fn toggle_dispatch` in `ui/bar.rs`, `ui/remotes_card.rs` |
| Quality rules rows (Behaviour) | Give agents these quality rules (switch, off by default); Give a coordinator's threads Eco mode and these rules (switch, on by default); while either is on, a switch each for Spacing and text, States, Reliability and Performance, with an Edit chip, and a Reset chip and "Edited" in dim text once changed; then Idle CPU target and Memory target (numbers) | `ui/standard_rows.rs`, `standards.rs`, `ui/bar.rs`, `ui/chat_menus.rs`, `config.rs` | `fn standard_rows`, `fn standard_row`; `GROUPS`, `fn text`, `fn edited`; `NUMBERS[8]` and `[9]`; `fn standards`, `fn as_thread`, `fn as_lead`, `build_standards`, `thread_eco`, `standards_off`, `idle_cpu`, `idle_memory` |
| Design system rows (last groups of Behaviour) | Give agents your design system (switch, off by default); while on, text fields in the groups Fonts, Colours (a dot that opens the colour picker, "Not a colour" in red for what cannot be read), Layout and Look, Notes with four lines last | `ui/design_rows.rs`, `design.rs`, `ui/bar.rs`, `ui/claude_card.rs`, `ui/settings.rs`, `config.rs` | `fn design_rows`, `fn design_row`, `fn design_field`, `fn design_settle`, `fn design_undo`; `FIELDS`, `GROUPS`, `fn text`, `fn merge`, `fn rgb`; `Config::design`, `Config::rules`, `design_on`; `Shell::paint` |
| Chats can call other chats (Behaviour switch) | Tools a chat uses to start, read and resolve other chats; the called chat's `From <caller>:` title; the `Report from Nova:` message a caller gets when one finishes, fails or needs the user | `ui/bar.rs`, `calls.rs`, `main.rs`, `app/launch.rs`, `app/calls.rs` | `LAUNCH`; `Server`, `fn mcp`, `fn role`, `LEAD`, `fn reports`, `fn unchecked`; `fn call`, `fn call_start`, `fn report`, `fn deliver` |
| Time estimates (Behaviour switch, off by default) | Gives new and resumed chats the `time_left` tool and shows its number on the stats row | `ui/bar.rs`, `calls.rs`, `main.rs`, `app/launch.rs` | `LAUNCH`; `fn estimate`, `fn tell_time`; `fn call_args`; `Store::left` |
| Learn from mistakes (Behaviour switch, under Unified agents, off by default) | Turns on noticing mistakes and corrections, and telling accepted lessons to chats | `ui/bar.rs`, `ui/lessons_card.rs`, `lessons.rs`, `main.rs`, `app/send.rs` | `LAUNCH`, `LESSONS_ROW`; `fn switch_lessons`; `fn learns`, `fn noticed`, `fn learn` |
| Accept lessons without asking (Behaviour switch, under Learn from mistakes, off by default) | New lessons are used at once and a notice says so; without it the notice says one waits | `ui/bar.rs`, `ui/lessons_card.rs` | `LAUNCH`; `fn lessons_fresh` |
| Long-term notes rows (end of Behaviour) | Notes folder (Choose, Change, Remove), then while one is set a row for each subfolder Nova never reads, "Add a subfolder Nova never reads…" and Keep and update notes without asking (switch, off by default); Search by meaning (Download with its size, percent and Cancel, "On" with Remove, a red reason with Try again) | `ui/vault_rows.rs`, `meaning.rs`, `config.rs`, `main.rs` | `fn vault_rows`, `fn vault_row`, `fn choose_notes`, `fn never_notes`; `fn state`, `fn download`; `notes_folder`, `notes_never`, `notes_auto`, `fn notes_for`; `Action::NotesFolder`, `Action::NotesNever` |
| Other models and backup rows (after them) | Keywords for models (typed), Second opinion after changes (switch), Second opinion model (typed), Settings backup (Back up, Restore) | `ui/extra_rows.rs`, `ping.rs`, `backup.rs` | `Shell::extra_row` |
| One instructions file for every CLI (Behaviour switch, off by default) | Turns on the NOVA.md rows in the Memory card and the project Memory tab | `ui/bar.rs`, `instructions.rs` | `LAUNCH`; `config.unified_instructions` |
| Continue a chat when its usage limit resets (Behaviour switch, off by default) | A chat that stopped on a usage limit is sent a carry-on message about a minute after the reset; no region of its own beyond a toast | `ui/bar.rs`, `main.rs`, `app/handoff.rs`, `agents/handoff.rs` | `LAUNCH`; `fn await_reset`, `fn continue_reset`; `reset`, `RESET` |

### 4c. Other cards (More menu)

Library (Artifacts, Skills, Plugins, Connectors, Permission rules, Claude Code settings), Manage (Background tasks, Scheduled prompts, Usage history, System, Installation, Devices) and Code (Projects, Source control, Worktrees, Workflows, Memory, Cloud session, Import sessions, Notes, Lessons) are group cards: tabs with icons on the left like Settings, the tab's card on the right. Every card over the window has a close button right of its pin and chevron (`fn header_buttons`).

| Card | What you see | File | fn/struct |
|---|---|---|---|
| Group cards (Library, Manage, Code) | A line under the header and one right of the tab rail (`fn split_lines`); the rail, with the running count on Background tasks; tabs not on screen keep their state in `Panel::parked` | `ui/controls.rs`, `ui/bar.rs`, `ui/panel.rs` | `GROUPS`, `Panel::group`, `fn group_rail`, `fn turn_tab`, `Panel::turn`, `fn focus_on` |
| Library search and order | Search box over the tabs with an All / open tab switch and a button for the open list's order; with words in it, results grouped by tab with counts replace the tab's card, and the rail dims while it looks in all of them | `ui/library_card.rs`, `ui/controls.rs`, `ui/bar.rs`, `ui/panel.rs` | `struct Library`, `SORTS`, `fn sorted`, `fn library_bar`, `fn library_results`, `fn library_load`, `fn library_go`; `fn search_bar`, called from `fn panel` |
| Artifacts | Documents and claude.ai pages the agents made, under their chat's title, newest first; a click on a document opens it in that chat's preview, on a claude.ai page in the browser, on the title the chat | `ui/artifacts_card.rs`, `ui/artifacts.rs` | `Shell::artifacts_card`, `fn toggle_artifacts` |
| Cloud session | Note, prompt box, folder line, whose cloud runs it (only with Codex, Kiro or Copilot on) and Send | `ui/cloud_card.rs`, `agents/cloud.rs` | `Shell::cloud_card`, `fn cloud_prompt` in `ui/bar.rs`, `ui/bottom_bar.rs` |
| Claude Code settings | Settings file editor: pages General, Permissions, Environment, Subagents (`CLAUDE_PAGES`) on the left of the navbar, scope pills on the right | `ui/bar.rs`, `ui/claude_card.rs` | `fn claude_card`, `fn run_claude` |
| Permission rules | Deny, Ask and Allow groups of Nova rules every provider's requests are checked against, each with its scope, Edit and Delete (Undo puts it back); Add row with pattern field and verdict, scope and Save chips (Add, verdict, Save, Edit and Delete are icons with tooltips; scope is words); a bad pattern is refused with the reason | `ui/rules_card.rs`, `rules.rs` | `Shell::rules_card`, `fn toggle_rules`; `rules::check`, `rules::load`, `rules::save` |
| Background tasks | The queue of heavy commands on top when it is not empty (what runs, what waits, chat, time), then shells and agents left running, output | `ui/bar.rs`, `ui/tasks_card.rs`, `ui/queue_rows.rs`, `joint/queue.rs` | `fn tasks_card`, `Shell::queue_rows`; `Shared::look` |
| Scheduled prompts | Timers, soonest first, then prompts that wait for an event (`events.rs`), two lines each: prompt and time, then a menu for the chat (new each time, keep one, continue this one), the chat's title, and the reason with **Try again** when a run failed | `ui/schedules_card.rs`, `schedule.rs` | `fn schedules_card` |
| Connectors (MCP) | Active and Browse pills: servers with their tools and logs; add by hand, known servers, registry search; with "Share MCP servers and skills with every CLI" on, a user server row gets a Share or Take back chip and "in N of M CLIs" | `ui/bar.rs`, `ui/connectors_card.rs`, `ui/share_row.rs`, `agents/share.rs` | `fn connectors_card`, `fn mcp_logs`, `fn tool_switch`, `Shell::share_mcp` |
| Installation | CLI check, sign-in, paste token; Claude and Codex plan rows with Change plan; each provider CLI's version row with Update (several run at once; npm ones queue, "Waiting"), whose progress, result and failure show on that provider's own row; Update all row when two or more are out | `ui/bar.rs`, `ui/setup_card.rs`, `setup.rs` | `fn setup_card`; logic in `setup.rs` |
| Devices | This computer, the SSH and WSL remotes, phones, and simulators, each kind under a heading; a row unfolds to its details, a stopped WSL distro has a Check button, and Refresh at the top right looks again | `ui/devices_card.rs`, `devices.rs` | `fn devices_card`, `fn toggle_devices`; `fn start`, `fn wake`, `fn computer`, `fn handhelds`, `fn facts` |
| Remotes (WSL, SSH) | Hosts, distros, path | `ui/bar.rs`, `ui/remotes_card.rs`, `remote.rs` | `fn remotes_card`, `fn load_distros` |
| Memory | Memory files list and editor; with the NOVA.md switch on, each of User and Project starts with a NOVA.md row (Adopt or Create chip, delete), the CLI files it writes indented under it ("from NOVA.md", "changed outside Nova" with a Take and Overwrite line, "not created" with Create) | `ui/memory_card.rs`, `memory.rs`, `instructions.rs` | `Shell::memory_card` (`Line::Fix`, `fn nova_do`), `fn toggle_memory`; `fn scan`; `FILES`, `fn render`, `fn merge`, `fn regenerate`, `fn adopt`, `fn take` |
| Notes (tab of Code, with the number of proposals) | Search field, a folder dropdown when projects have their own, "Proposed by agents" with a row for each, then the matches or every note; right of it the note in the editor, or a proposal with its reason, chat, changed lines and Accept, Edit, Skip (Open note, Keep, Delete for an outdated one); a Choose a folder chip while there is none | `ui/vault_card.rs`, `vault.rs` | `Shell::vault_card`, `fn vault_proposal`, `fn vault_file`, `fn vault_accept`, `fn vault_news`, `fn toggle_vault`; `fn find`, `fn call`, `fn propose`, `fn accept`, `fn resolve` |
| Lessons (last tab of Code, with the number of proposals) | Left the lessons in the groups Proposed, In use, Seen in one chat so far and Retired; right of them the picked lesson: its rule (a field while editing), when it applies, why, where, how it is applied and how often it was told, with Accept, Edit, Skip, or Edit, Remove, or Use again, Remove; a line of its own while the switch is off or the list is empty | `ui/lessons_card.rs`, `lessons.rs` | `Shell::lessons_card`, `fn lesson_detail`, `fn lesson_accept`, `fn lesson_drop`, `fn lesson_back`, `fn lessons_news`, `fn toggle_lessons`; `Hub`, `fn take`, `fn took`, `fn told` |
| Skills, Plugins (two tabs of Library) | Skills: Skills and Browse (public skills from skills.sh and marketplace plugins, with Install); Plugins: Plugins, Marketplaces, Hooks; with sharing on, a user skill row gets a Share, Replace theirs or Take back chip | `ui/skills_card.rs`, `ui/share_row.rs` | `Shell::skills_card`, `fn browse_list`, `fn skill_search`, `fn toggle_skills`, `fn plugin_job`, `Shell::share_skill` |
| Projects | Project list (with Paused; Remove turns the row into a question with a tick and a cross; Remove, Add, New, Folder and their confirm buttons are icons); an open project has the tabs Instructions, Pinned files (a clicked file opens in the editor beside the list, or over it when narrow), Memory, Settings (defaults, folders and the long-term notes folder), Design (switch with a Reset chip, design file, then the fields of the Design system rows; an empty one shows the value from Settings with "Global" in dim text) and Threads (coordinator row with Start or New and Pause or Resume, the task list with each task's state, a click opens its thread, then its threads, with the check round of a running check, under status groups with Resolve or Reopen, then other chats) | `ui/projects_card.rs`, `ui/design_rows.rs`, `config.rs`, `main.rs`, `app/team.rs` | `Shell::projects_card`, `fn project_design`, `fn project_file`, `fn thread_rows`, `fn task_rows`, `fn group`, `fn toggle_projects`; `struct Project`; `Team::of`, `team::stand` (`team.rs`); `fn coordinate`, `fn pause`, `fn resolve` |
| Workflows | Rules that pick the provider, model, effort and mode per Nova action, prefix or keywords: list with Up, Down, Remove (Undo), New rule, Start from examples; a rule's edit view; skipped rules in amber | `ui/workflows_card.rs`, `workflows.rs`, `main.rs`, `app/launch.rs` | `Shell::workflows_card`, `fn toggle_workflows`; `routed`, `skipped`; `fn work`, `fn launch_ruled` |
| Source control | Pull requests and issues agents worked on, two lines each: number and title, state, project, what was done and chat; New issue button in the card's header; Time, Project and Number heads sort; a pull request opens the review card, an issue GitHub, the buttons the chat and GitHub | `ui/source_card.rs`, `pulls.rs`, `agents/parse.rs` | `Shell::source_card`, `fn listed` (shared with Worktrees), `Shell::note_code`; `pulls::sync`, `pulls::refresh` |
| Pull request | Large card: file list on the left (Overview, folders, files with counts, viewed marks and comment counts), the overview or one file's diff on the right with threads, drafts and the comment box under their lines (above the diff when their line is lost, in the overview when the file is gone), the review bar at the bottom, which takes the whole right side in a small window; header buttons open GitHub and load again | `ui/review_card.rs`, `review.rs`, `ui/inspect.rs` | `Shell::open_pull`, `Shell::pull_card`, `fn pull_files`, `fn pull_file`, `fn pull_over`, `fn pull_foot`, `struct Slots`; `review::load`, `review::submit` |
| New issue | Form card: repository and template pickers, title, description, labels, assignees and milestone pickers, note and Clear / Create issue at the bottom; after creating, the number with Open on GitHub and New issue | `ui/issue_card.rs`, `issue.rs` | `Shell::open_issue`, `Shell::issue_card`, `fn issue_menu`, `fn issue_made`; `issue::learn`, `issue::create` |
| Worktrees | The linked git worktrees of known projects with branch, changes, last change and chat; Open folder, New chat here, Remove (asks again); Clean up in the card's header turns the list into what goes and what stays with the reason, with Remove and Cancel in the header | `ui/worktrees_card.rs`, `agents/git.rs`, `joint.rs`, `joint/tree.rs` | `Shell::worktrees_card`, `Shell::tidy_chips`, `Shell::tidy_rows`, `fn refresh`, `fn remove`; `Crew::check`, `tree::verify`, `tree::remove`; `git::linked_trees`, `git::look_at_tree` |
| Usage history | Tokens per model in strand colours for every provider with logs on disk (`usage.rs`, `usage/providers.rs`), bars grow in on a range switch; By provider rows (share of sessions bar, sessions, messages, tokens or "not reported", and an auto-fix CI and diff hunk line from `usage/outcomes.rs`) or By project rows (temp folders left out), picked by a second navbar under the chart; under that navbar and above the rows a donut of the shares (top five and Other, total in the middle, hovered slice lifted with the row's tooltip); the donut's slices and the rows' bars are split into bands in the strand colours of their models; range switch (Today by the hour, 7 days, 30 days, All time) | `ui/history.rs` | `Card::draw` (file's `fn draw`), `fn slices`, `fn colours`, `fn share_bar`, `fn slice_at`; `fn insights` in `ui/bar.rs`, `ui/bottom_bar.rs`; `Ui::slice` in `ui/mod.rs` |
| System | Four rings (CPU, memory, disk, GPU; hover for figures), the **Detailed** switch with a bar per thread and a line per device under it (temperatures, clocks, throughput, power), then By agent / By project pills and a two-line row per chat or project with a CPU bar, then a note on chats left out; a tab of Manage | `ui/system_card.rs`, `system.rs`, `system/extra.rs` | `Shell::system_card`, `fn rings` (shared with the Dashboard), `fn bars`, `Config::system_details`; `fn details`, `struct Extra`; `fn system_use`, `fn toggle_system`; `Monitor::watch`, `fn measure`, `fn owners`, `Source::read` |
| Doctor | Environment checks | `ui/help_card.rs`, `doctor.rs` | `Shell::doctor_card`, `fn open_doctor` |
| Dashboard | One line per item under section heads that open the full card: usage and today's tokens, needs you, background tasks, scheduled prompts, active agents, the four System rings, CLI updates, release notes, and (off at first) recent artifacts, pull requests and issues, worktrees; **Edit** in the header swaps the sections for switches and up and down arrows | `ui/dashboard_card.rs`, `ui/history.rs` | `SECTIONS`, `Shell::dashboard_card`, `fn dashboard_lines`, `fn cli_updates`, `fn known` (joins new sections to a saved list), `Shell::known_pulls`, `Shell::known_trees`, `fn dashboard_choice`, `fn arrange_chip`, `fn go`, `fn toggle_dashboard`; `Card::today`; `Config::dashboard` |
| Release notes | Search field at the top, Nova / Claude Code pills over a list of versions on the left, the notes on the right, back to top button bottom right once scrolled | `ui/help_card.rs`, `notes.rs` | `Shell::notes_card`, `fn rail` and `fn search_bar` in `ui/bar.rs`, `ui/controls.rs`, `fn toggle_notes`, `BackToTop` in `ui/sessions.rs` |
| About Nova | Orb, version and system with a copy icon, one sentence, chips to the source, releases, privacy page and licence | `ui/help_card.rs` | `Shell::about_card`, `fn toggle_about` |
| Report a bug | Note, Copy and Open issue chips, then the exact text that is copied | `ui/help_card.rs`, `report.rs` | `Shell::report_card`, `fn report`; `fn log` (what is kept of the log), `fn scrub` |
| Sign out, feedback | Commands | `ui/help_card.rs` | `fn sign_out`, `fn feedback` |

---

## 5. Sessions list card

```
+------------------------------------+
| Sessions  N    [sort] [pin] [v]    |  header (drag to move)
| [search ............] [group][eye] |  group by project, show archived
|------------------------------------|
| > Active work                N     |  chats running now, whatever their folder
| > folder or project          N     |  group header (folds; hovered, N is [a])
|  [dot] session title  [*][a][r][x] |  rows (star, archive, rename, delete)
|     subagent row                   |
|     > work · 3 chats               |  folder its agents made (folds)
| > Archived folders           N     |  last, shut at first; folders, then sub folders
| [back to top]                      |
| N selected        [Delete N] [x]   |  bulk bar (Ctrl/Shift click, Ctrl+A)
+------------------------------------+
```

| Region | What you see | File | fn/struct |
|---|---|---|---|
| Whole card (header, search, rows, scroll, resize, back to top) | Layout and click handling | `ui/sessions.rs` | `Sessions::build` |
| Which rows show, order, subagent nesting | Filter, sort, urgency | `ui/sessions.rs` | `fn rows`, `fn listed`, `enum Row`, `fn urgency` |
| Other providers' chats after a restart | Listed again from `chats.json` and `chats/<id>.json` in the app data dir; read-only ones hand off to a new chat | `agents/chats.rs`, `main.rs`, `app/recover.rs`, `app/launch.rs` | `chats::restore`, `chats::keep`, `chats::forget`, `fn take_restored`, `fn carry_on` |
| Star, archive, group by project | Starred first, archived hidden (also from the scene), folder headers; saved in `config.toml` | `ui/sessions.rs`, `scene/live.rs` | `fn shelved`, `fn grouped`, `fn group_name`, `Sessions::hidden`; `set_hidden` |
| Active work | The first group: main chats that are working or waiting on you, with their folder at the right; a chat goes back to its folder a few seconds after it rests | `ui/sessions.rs`, `ui/nest.rs` | `ACTIVE`, `LINGER`, `Tree::active`, `fn grouped` |
| Archive a folder | On a hovered folder row in place of its count, and in its right-click menu; takes everything under the folder, and a new chat there brings it back | `ui/sessions.rs`, `ui/nest.rs`, `config.rs` | `fn shelve_folder`, `Sessions::settle`, `Nest::away`; `Config::archived_folders`, `fn put_away`, `fn bring_back` |
| Archived folders | The last group, shut until you open it: each archived folder with its sessions, and its sub folders with theirs, all folding; a hovered folder has an Unarchive button. Not there while the eye shows archived folders in their usual places | `ui/sessions.rs`, `ui/nest.rs` | `ARCHIVED`, `Sessions::stored`, `Nest::shelves`, `Seat::shelf` |
| Folder dropped on a folder | The middle half of a folder row fills while another folder is held over it; the drop moves all its chats there, and "Take out X" in the right-click menu undoes it | `ui/sessions.rs`, `ui/nest.rs`, `config.rs` | `INTO`, `fn movable`, `Config::merge_folder` |
| Group and show-archived toggles | Two icon buttons right of the search field | `ui/sessions.rs` | `Sessions::build` (the `toggles` array) |
| Multi-select and Delete N bar | Ctrl/Shift click, Ctrl+A, bottom bar that asks once more | `ui/sessions.rs` | `fn pick`, `Sessions::bulk_bar`, `fn confirm_bulk` |
| Deleting sessions off the UI thread | Recycle Bin, then the notice | `main.rs`, `app/act.rs`, `app/poll.rs` | `fn delete`, `fn recycle_session`, `nova_deleted` in `fn pump`; text in `sessions::deleted` |
| Saved position and size | Card layout on disk | `ui/sessions.rs` | `fn load_cards`, `fn save_cards`, `fn layout` |
| Open, close, Esc | Toggle logic | `ui/sessions.rs` | `fn toggle`, `fn dismiss`, `fn escape` |
| How the list stacks with chats and Esc order | Which card is on top | `ui/bar.rs` | `Shell::build` (`sessions_top`) |
| Status dot colours | Working, waiting, done, error | `ui/inspect.rs` | `fn status_color`, `fn status_icon` |

---

## 6. Hover card and tip labels

| Region | What you see | File | fn/struct |
|---|---|---|---|
| Tip label at each strand's end | Title, the work mode's icon for a chat started in one, and status; hidden when overlapped | `ui/inspect.rs`, `ui/picks.rs` | `fn labels`, `struct Tip` (`mode`); `fn mode_icon` |
| Hover card | Title, model, stats, last steps, Allow and Deny | `ui/inspect.rs` | `fn card`, `fn stats` |
| Peek card | A strand's chat, read only, while `Space` is held on it; the wheel scrolls it | `ui/peek.rs`, `main.rs`, `app/frame.rs` | `Shell::peek`, `fn peek_card`; `State::key` |
| Hover card linger and placement | Stays 0.12 s after cursor leaves | `main.rs`, `app/pointer.rs` | `fn update_hover`, `HOVER_LINGER` |
| Folder cluster labels | Faint folder name in the scene | `ui/inspect.rs`, `ui/bar.rs` | `fn labels` (folders arg); `View.folders` in `Shell::build` |

---

## 7. Menus, tooltips, dialogs

| What | File | fn/struct |
|---|---|---|
| Generic popup menu (animated, scrolling, keyboard) | `ui/mod.rs` | `Ui::menu`, `struct Menu` |
| Tooltips / hints | `ui/mod.rs` | `Ui::hint`, `Ui::hint_beside`, `Ui::hints` |
| Chat "..." menu, git menu, rewind menu, diff chip menu | `ui/chat_menus.rs` | `fn card_menu`, `fn git_menu`, `fn rewind_menu`, `fn diff_menu` |
| Command palette (Ctrl+K): search field near the top with a result list under it, over everything else | `ui/palette.rs`, `ui/bar.rs`, `ui/bottom_bar.rs`, `ui/chat_menus.rs`, `ui/settings.rs` | `fn open_palette`, `fn palette`, `fn commands`, `fn rank`; "In messages" rows from `fn said`; a picked session flies to its strand through `fn fly_to` and `Camera::face`; other rows come from `fn more_items`, `fn card_items`, `fn setting_rows` |
| Picture viewer: the clicked picture enlarged over a dimmed window, its name, "N of M" and Open under it, round back and next buttons at the window's sides | `ui/media.rs`, `ui/bar.rs` | `Ui::viewer`, `struct Viewer`; called at the end of `Shell::build` (`asked`) |
| Quick-entry popup (Ctrl+Alt+Space): its own small borderless window with one prompt line, shown over any app | `quick.rs`, `main.rs` | `struct Quick`, `fn build`, `State::open_quick`, `close_quick`, `quick_frame`, `quick_event`; `TrayEvent::Quick` |
| "Quit Nova?" / "Update Nova?" card while agents run: the nucleus, how many agents stop, Quit or Update, Not now, over the dimmed window | `ui/leave_card.rs`, `main.rs`, `app/window.rs` | `fn leave_card`, `fn wide_button`, `fn ask_leave`; `fn may_quit` |
| Tray icon menu: show Nova, ticks for notifications, quiet hours and launch at login, updates, quit | `main.rs`, `app/window.rs`, `platform/windows.rs` | `fn tray_event`; tray in `platform/windows.rs`; `Config::toggle_quiet` |
| Folder chooser (native) | `main.rs`, `app/act.rs`, `app/launch.rs` | `fn choose_folder`, `fn browser` |
| Drag-and-drop highlight and drop handling | `ui/bar.rs`, `main.rs`, `app/pointer.rs` | `fn drag_over`, `fn drop_text`; `fn dropped` |

---

## 8. Toasts (Windows notifications)

Not drawn by the UI renderer: OS toasts with Allow, Deny, open actions.

| What | File | fn/struct |
|---|---|---|
| Build and show a toast for an agent event | `toast.rs` | `fn for_agent`, `fn show`, `fn post` |
| Toast button and click parsing (`nova-toast:` links) | `toast.rs` | `fn parse`, `fn uri`, `fn verdict` |
| Remove and clear toasts | `toast.rs` | `fn remove`, `fn clear`, `fn register` |
| When a toast fires, taskbar flash | `main.rs`, `app/notify.rs` | `fn alert`, `fn notify`, `fn toast`, `fn toasted` |
| Which kinds of toast show (Settings > Notifications) | `toast.rs`, `config.rs`, `ui/bar.rs`, `ui/settings.rs` | `enum Kind`, `fn kind`; `Config::tells`; `TOGGLES`, `fn alert_kind` |
| Update ready toast (Install now) and the install when idle or on quit | `main.rs`, `app/window.rs`, `update.rs` | `fn tray_event` (`Downloaded`), `fn idle_update`, `fn install_update`; `install_when_idle`, `installer_args` |
| Usage alerts at 60%, 75% and 90% of a usage window (once per step, again after the window resets; an in-app notice while Nova is in front) | `toast.rs`, `app/notify.rs`, `main.rs` | `UsageWatch`, `fn usage_windows`, `fn usage`; `fn usage_alerts` |
| In-app short notice (not a toast) | `ui/toasts.rs` | `fn notices` (`self.notice`) |

---

## 9. Splash

Win32 popup window with the animated composing orb, shown while the main window loads.

| What | File | fn/struct |
|---|---|---|
| Window, loop, painting | `splash.rs` | `Splash::show`, `fn paint`, `fn composing` |
| Where it is created | `main.rs`, `app/window.rs` | `fn resumed` (the `splash::Splash::show` call) |

---

## 10. Setup and first run

| What | File | fn/struct |
|---|---|---|
| Installation tab (CLI check, sign in, paste) | `ui/bar.rs`, `ui/setup_card.rs` | `fn setup_card`, `fn toggle_setup`, `fn open_setup`, `fn check_cli` |
| CLI detection, install and login jobs | `setup.rs` | `fn detect`, `fn check`, `fn run`, `fn watch`, `fn paste`, `fn update_cli`, `fn verdict` |
| Demo of setup for captures | `ui/setup_card.rs`, `setup.rs` | `fn demo_setup`; `fn demo` in `setup.rs` |

---

## 11. Help

Nova has no separate help window. Help-like surfaces are cards in 4c: Doctor, Release notes, About Nova, Report a bug, Feedback (`ui/help_card.rs`), plus hotkey list under Settings > Hotkeys (`fn settings`, `HOTKEYS` in `config.rs`). Hints are tooltips (`Ui::hint`).

---

## Shared pieces

| Piece | File | fn/struct |
|---|---|---|
| UI draw pipeline (instanced quads, glass sampled from blurred scene, the lens from the sharp one) | `ui/render.rs`, `ui/ui.wgsl` | `UiRenderer::prepare`, `UiRenderer::draw`, `UiRenderer::set_backdrop` |
| Scene render pipeline, offscreen targets, resize | `scene/render.rs` | `fn pipeline`, `fn targets`, `fn resize` |
| Draw lists and text items | `ui/mod.rs` | `struct Ui`, `struct Quad`, `Ui::fill`, `Ui::text`, `Ui::text_in`, `Ui::text_areas` |
| Glass and card surfaces, and the bar's lens | `ui/mod.rs` | `Ui::panel`, `Ui::card`, `Ui::lens`, `Ui::popup` |
| Theme colours | `ui/mod.rs` | consts `TEXT`, `DIM`, `AMBER`, `RED`, `GLASS`, `BORDER`, `SELECTED`, `HOVER`, `CARET`, `RING` |
| Light theme colours | `ui/tint.rs`, `ui/ui.wgsl`, `ui/diagram.rs` | consts `PAPER`, `PAPER_TILE`, `PAPER_RAISED`, `SHADE`, `fn fill`, `fn text`; `PAPER_TILE`, `PAPER_POPUP`; `fn theme` |
| Model and strand colours | `scene/live.rs` | `fn model_color`, `fn model_rgb`, `fn family_rgb` |
| Status colours | `ui/inspect.rs` | `fn status_color` |
| Fonts (Inter, Literata, Cascadia Mono, Nova Icons) | `ui/mod.rs`, `assets/fonts/` | `enum Font`, `fn fonts`, `fn icon_font` |
| Icon glyph constants | `ui/icons.rs` | consts such as `GEAR`, `MORE`, `FOLDER_ICON`, `STOP_ICON` |
| Layout primitives | `ui/mod.rs` | `struct Rect`, `Ui::px` (scale), `Ui::measure`, `Ui::fit`, `const LINE`, `const CAPTION` |
| Scrolling lists | `ui/mod.rs` | `struct Scroll`, `Ui::scroll`, `Ui::scroll_top`, `Ui::scroll_cue` |
| Animation helpers (ease, glide, count-up, stardust) | `ui/anim.rs`, `ui/mod.rs` | `struct Glide`, `Ui::count`, `fn stardust`, `fn grow`, `fn ease`; consts `FAST`, `BASE`, `SLOW` |
| Text input engine | `ui/input.rs` | `struct TextInput`, `fn key`, `fn act` |
| Hit-testing (is cursor over UI?) | `ui/mod.rs`, `main.rs`, `app/pointer.rs` | `Ui::over_ui` and `Ui.hits`; `State::over_ui` in `app/pointer.rs` |
| Click, hover, button state | `ui/mod.rs` | `Ui::hovered`, `Ui::clicked`, `Ui::button` |
| Pointer, wheel, key routing to scene vs UI | `main.rs`, `app/pointer.rs`, `app/frame.rs` | `fn pointer`, `fn button`, `fn wheel`, `fn key`, `fn step` |
| Window edge resize | `main.rs`, `app/pointer.rs`, `ui/controls.rs`, `ui/bottom_bar.rs` | `fn edge_at` (window, `app/pointer.rs`), `fn edge_at` (card, `ui/controls.rs`), `fn resize_cursor` |
| Hotkey table and lookup | `config.rs`, `ui/controls.rs`, `ui/bottom_bar.rs` | `HOTKEYS`, `Config::key`; `fn shortcut` in `ui/controls.rs` |
| Hotkeys handled globally | `main.rs`, `app/act.rs`, `app/access.rs` | `fn act`, `fn ring_key` |
| Action results from the shell to the app | `ui/bar.rs`, `main.rs`, `app/act.rs` | `enum Action`; `fn act` in `app/act.rs` |
| Keyboard focus ring and Tab order | `ui/mod.rs`, `main.rs`, `app/access.rs` | `Ui::tab_from`, `Ui::describe`; `fn draw_ring` |
| Accessibility tree | `main.rs`, `app/access.rs`, `ui/mod.rs` | `fn tree`, `fn access_event`; `struct Access` |
| Frame pacing and adaptive rate | `main.rs`, `app/frame.rs` | `fn frame`, `AMBIENT_FRAME`, `ANIMATED_FRAME` |
| Tray, single instance, taskbar flash | `platform/windows.rs` | see `platform.rs` for the cross-OS entry points |
| Config and defaults | `config.rs` | `struct Config` |
| Error log (`logs` under the config dir, one file a day, last 7 kept), panic hook, running-chats file and unclean-exit marker | `crash.rs` | `fn hook`, `fn log`, `fn chat_failed`, `fn begin`, `fn record`, `fn end` |
