# Nova: design

Nova is a native desktop app that shows every working coding agent as a strand of light leaving an orange nucleus. Visual reference: https://jobhunt.asmcleod.com/. Repo: https://github.com/joezhuo2/nova.

## Decisions

| Topic | Decision |
|---|---|
| Stack | Native Rust, wgpu, fully custom UI (no egui, no webview) |
| Platform | Windows 11 first; macOS (Apple silicon) and Linux (x64) builds ship beside it; OS-specific code kept behind one module |
| Agents shown | Agents Nova spawns, plus Claude Code sessions started elsewhere |
| Providers | Claude Code, plus Codex, opencode, Kiro, Copilot, Gemini and Qwen through their own CLIs; each is switched on in Settings > Providers |
| External sessions | Read-only; once idle they can be resumed inside Nova |
| Background | Near-black space, very small white stars as on the reference |
| Second layout | Console: the same features on flat warm dark grey (`GROUND`, tiles `FLAT_TILE`, raised parts `RAISED`), session list docked left, chats as panes, one message box above the bar. No scene, glass, bloom or lens; slides, fades and the thinking orb stay. Orbit and Console switch live in `SLOW` with no overshoot |
| Third layout | Vault: long-term notes as stars in the Orbit space, on the same camera, bloom and glass. Pale blue to violet by top folder, warm orange when new, bigger and brighter when important. Matches keep their light and the rest drops to 7%. Names and folder names swap by zoom and never overlap. A read or changed note blinks for 4 s, or glows steadily with reduced motion. At rest nothing is drawn |
| Light Console | Warm paper: ground `#F0EEE6`, cards `#FAF9F5`, menus white, near-black warm ink. Colours are written once, for dark; `ui/tint.rs` maps each one to paper as it is drawn, by turning its lightness over and keeping its hue, then darkens it until text has 4.5:1 and marks 3:1 against the ground. Pictures and swatches are not mapped. Dark goes through no mapping at all. A switch opens the new look as a soft circle from the click in 0.45 s; Orbit has no light look, and the layout morph turns the colours over in its first third |
| Camera | Full orbit: drag to orbit, scroll to zoom, both eased |
| Cursor | Pushes nearby strands aside on a soft spring; star field lenses around it |
| Strand colour | Model, warm to cool by tier; each model's colour can be changed in Settings. Usage history uses the same colours for its bars, ring and shares |
| Strand length | Context window used |
| Strand pulse | Light travels along it on each tool call |
| Strand tip | Label with a status icon and the title; glows when the agent needs you or failed |
| Subagents | Thinner strand branching off the parent where it was spawned |
| Layout | Strands clustered by project folder |
| Finished agents | Dim steadily and dissipate after about 10 minutes; Settings changes the time and can cap the number of strands |
| History | The session list keeps every session, after its strand has gone too |
| Nucleus | Click opens the prompt bar; pulses with total activity; cools toward red as the 5h limit fills; flares on launch |
| `/` key | Opens the same prompt bar prefilled with `/` and command autocomplete |
| Strand click | Opens that agent's chat card: messages, tool calls, files, diff and terminal |
| Permissions | Asked in the agent's chat card and in its hover card; mode picker in the bottom bar |
| Chats calling chats | A switch in Settings > Behaviour, off by default, gives a chat tools to start, message and read up to 20 other chats, and a message when one finishes, fails or needs the user |
| Project coordinator | A chat started from a project's Threads tab that splits work into threads; the tab groups them by status and can pause them all |
| Window | Frameless, tray icon, close hides to tray |
| Alerts | Toast, taskbar flash and a sound; quiet hours hold them back |
| Rendering cost | Adaptive frame rate |
| Restart | Agents keep running while hidden; after a quit, recent sessions are rebuilt from transcripts |

## Scene

- **Stars**: a few thousand points, about one pixel, varied brightness. They shift radially away from the cursor (gravitational lens), strongest within about 120 px. Each dims and comes back for under a second every 9 to 23 s, at its own time. Settings > Visual turns the blink off and picks one of three densities.
- **Nucleus**: white-hot centre fading to orange `#FF7A1A`, with bloom. Breathing rate follows the number of working agents. Hue moves toward red as the 5h usage rises. A short flare plays when a strand is released.
- **Strand**: a bundle of about seven fine filaments following one curve, additive blending, so it reads like the reference. It drifts slowly on its own.
- **Colours**: Fable gold `#FFD36B`, Opus orange `#FF8A3C`, Sonnet pale blue `#9CC4FF`, Haiku ice white `#EAF4FF`, unknown model grey `#8A8F98`. These are the defaults: Settings > Visual has a colour row for each model that is on. The model name is also in the hover card, so colour is never the only cue.
- **Length**: from a minimum to a maximum as context goes 0 to 100%.
- **Pulse**: one bright packet runs nucleus to tip per tool call. A waiting agent is still.
- **Tip label**: a status icon and a short title, with the work mode's icon (Fast, Persistent, Eco, Feather or Ultracode) between them for a chat started in that mode. The status word (`Working`, `Waiting`, `Needs permission`, `Done`, `Error`) joins it while the strand is hovered or selected. Where labels overlap, the agent that needs you most keeps its label, and the folder label counts the ones it hides (`+2`).
- **Alert glow**: the tip blinks amber for a permission or input request, red for an error. Status icons and words stay uncoloured everywhere else, as do line counts, the bell, the More button and their counts.
- **Subagent**: forks from the parent at the parent's length at spawn time, thinner, in its own model colour.
- **Folder clusters**: each folder owns a stable direction on the sphere; its strands leave within a cone around it, with a faint letter-spaced folder label.
- **Fade**: when an agent ends or waits for a message its strand loses brightness over 10 minutes, then is removed. Interacting with it resets the fade. Settings > Visual sets the minutes (0 means never) and the most strands the scene shows.
- **Motion**: every spring is critically damped (no overshoot). Scroll input sets a target; the shown value eases toward it. The same easing drives camera zoom and list scrolling. Interface tweens use three durations on one ease-out curve: 120 ms for hovers, presses and fades, 200 ms for menus, tabs and small moves, 320 ms for folds and panels. Reduce motion in Settings turns the tweens off. The progress timeline's dots slide over `COUNT` when steps come and go, fade between their colours, and the working step breathes (a 3.4 s swell of its size and halo); reduced motion jumps them and stops the breathing. Its colours: pending hollow `FAINT`, done the same grey filled, in progress `TEXT`, failed `RED`, waiting `AMBER`. A navbar's pill reaches for the new tab first and lets go of the old one a moment later. The highlight in a menu glides after the pointer and jumps for the arrow keys.
- **Numbers**: a number that changes while it is on screen counts to its new value over 600 ms, ease-out cubic, from wherever it is (`COUNT` in `ui/anim.rs`). One component does it: `Ui::count` for the value, `count_n` for a whole number, `counted` for a text (the text is written again on every step, so units and plurals stay right), `counted_in` when something stands to its right (it also returns the widest text of the count, to lay out with), `tally` for "3 files", `count_until` for the end of a countdown (its normal tick does not count) and `counted_text` for a figure that arrives as text. Digits have one width, and a count between two texts of the same length takes the room of the new one and never writes anything longer (`held` in `ui/anim.rs`). The key names the place and the thing, with the chat, folder or period in it, so another chat's value never counts into this one; the first draw, reduced motion and a window that was hidden show the number at once, and a key that is not drawn is dropped. Changes less than 250 ms apart share one count, after which they show at once, so a value that never rests asks for no extra frames. Screen readers and tooltips get the end value. Not counted: ids, versions, issue and pull request numbers, dates, ports, clocks and ages that tick, ordinals (round 3, step 2), numbers in messages, and numbers being typed.
- **Type**: Inter for text, in medium for labels; Literata for titles, the closest open fonts to the Claude app's sans and serif; Cascadia Mono for code and file paths. Both bundled fonts ship with the app, and so do the icons: Nova Icons, a subset of Microsoft's Fluent UI System Icons (MIT) mapped onto the Segoe codepoints, which draws wherever the Segoe icon fonts are missing. Markdown prose reads at 1.5 leading, interface rows at 1.3.

## Colour roles

Every interface colour is named by its role in `ui/theme.rs`, so a role changes in one place; a test fails on a colour literal anywhere else in `src/ui`.

| Role | Colour | Used for, and nothing else |
|---|---|---|
| Act here | Nova orange `#FF7A1A` (`ACTION`), darker behind words (`ACTION_FILL`) | Caret, focus ring, send, the primary button, the mark under the active tab |
| Where you are | Blue (`HERE`) | Selected row or choice, pane in use, drop target; as an icon (`LIT` `#A0C4FF`), the mode and specialization that are on |
| Text | Three solid tones: `TEXT` `#ECEEF4`, `DIM` `#C4C6CC`, `FAINT` `#A5A7AD` | Primary, secondary, faint. Never made by lowering opacity, so words stay clear over a bright strand; opacity is only for fades and disabled rows |
| On | White with a dark knob or tick (`ON`) | Switches and check boxes |
| Neutral washes | White at a low opacity (`KEY`, `HOVER`, `KEY_HOVER`, `MARKED`, `MINE`) | Buttons, hovers, selected text, the tint behind what you sent |
| Diff | Green `ADDED` and rose `REMOVED`, with their fills | Only inside a diff |
| Status | `AMBER` `#FFC857` waits for you or warns, `RED` failed, `CAUTION` a limit filling up | Always beside an icon, a word or a number |

Colours that are data keep their own names: model and strand colours, the light round a working card (the strand's model colour, violet in Ultracode), the context parts and code syntax. Done, on and running are neutral and told apart by their icon. Links are underlined, not coloured.

## Spacing and shape

Sizes have names beside the colours in `ui/theme.rs`. They apply in both layouts.

| Part | Sizes | Used for |
|---|---|---|
| Gaps, padding, insets | `S4` `S8` `S12` `S16` `S24` `S32` | 4 to 8 inside a group, 24 between groups; nothing between these steps. Strokes, icons, type and nudges of 1 to 3 px are not on the scale |
| Row heights | `ROW_LIST` 28, `ROW` 32, `ROW_HEAD` 40 | Menus and lists; settings rows, fields and buttons; headers and the bar |
| Corners | `ROUND_CARD` 14, `ROUND_TIP` 10, `ROUND` 7 | Cards and popups; tooltips and notices; buttons and rows. A shape inside another takes the outer corner minus the padding between them |

- **One left edge**: title, tabs, body and message box of a card start 24 px in from its edge. A tinted list reaches out past that line (`Ui::well`), and so does the light on a row (`Ui::bleed`), so the words inside still start on it.
- **Turns**: 24 px between one turn and the next, 8 inside it. Tool calls and changed files are 28 px rows, set in under the message they belong to.
- **Settings**: a row lights up under the pointer, and the column stops at 480 px (`CONTENT_W`), so a switch sits near its label.
- **Scrolling lists**: words fade over the last 16 px at an edge that hides more (`Ui::soften`), instead of being sliced. High contrast keeps them solid.

## Interface

**Bottom glass bar** (a clear pill with round ends that bends the strands and stars behind it, most at the rim and hardly at all in the middle; over empty space only a faint outline shows, and the rim glows only where light is behind it; solid black in high contrast; cards are the same glass, bending only in the blank border around their content and never behind text or icons, with a dark, slightly see-through middle that keeps the colour behind it):

`[settings] (rings) 62% | [folder] halo | Fable 5.2 | High | Auto | [mode] [role] [pins] [more] [bell] 3`

- Settings: General, Visual, New agents, Behaviour, Hotkeys, Accounts, Providers, Notifications, Voice, with a search over all of them.
- Usage: one set of rings per provider that is on; Claude's are its 5h and 7d windows. A ring with no data yet is an empty track. Past 60% the higher percentage is written beside the rings; the other providers' rings carry a letter (C, O, K). Hovering a provider's rings shows its percentages and their time to reset; a click pins that card. Settings > Providers can turn the numbers and the letters off.
- Folder: monochrome icon and folder name, or `none`. Click opens the native folder picker and a recent-folders list. With no folder, new agents run in a per-agent scratch directory under Nova's data folder.
- Model: click opens a list of the models that are on, with a tick on the current one.
- Effort: click opens a list of the levels the CLI accepts.
- Mode: Auto, Manual, Accept edits, Plan.
- Mode button: the icon of the mode the chat in focus runs in, or new agents start in, in the model's colour while one is on.
- Specialization button: the same as the mode button, for the open chat's specialization or the next new chat's; a graduation cap while none is on.
- Pins: the More rows the user pinned, as many as fit.
- More: a menu in three groups (chats and Claude Code's own settings, work in progress, Nova itself), with a count badge while tasks run. The bar's menus open over the cards.
- Session list, first in the More menu: a card with every session, the ones that ask for a permission or failed on top.
- Needs you: a bell and a count of the agents that wait on a permission, a question or a plan. Hovering lists them; a click goes to the next one. It is hidden at zero.
- The bar sets defaults for new agents. While a chat card is open it shows and changes that agent's values.

**Popups** (menus, tooltips, the usage card, the context popup, the command palette, the colour picker): near-black and almost solid, with the bar's faint outline. They never bend the scene, since they can open over a card. The context popup is the one place with category colours: eight fixed hues checked for colour blindness, one for each part, with grey for parts not in use. Corners are 14 px, 10 for tooltips, and row highlights follow the corner.

**Prompt bar** (centred):

- Opens on nucleus click (empty) or on `/` (prefilled, with autocomplete of slash commands and skills). Enter releases a new strand. Escape closes.
- Pasting text or an image with nothing open starts a prompt with it.

**Settings and Release notes** (glass, 760 x 440, smaller in a small window): a search field across the top, the sections or versions down the left with a pill on the one shown, its rows or text on the right.

**Chat card** (glass, movable and resizable, several can be open):

- Opens on strand click, aimed at that agent. The header has the title, the folder, stop, pin and a chevron that folds the card.
- Tabs: Messages (with each message's tool calls under it, or in their own Tool calls tab when the setting is off), Files, Diff, Terminal, and Team or Workflow once the agent has subagents. Lists scroll with easing.
- While the agent works, a light in its strand's model colour runs round the card's faint outline and fades out behind itself. In an Ultracode chat two violet lights run round it, half a turn apart.
- The card is only as tall as its messages need, up to its usual size.
- Notices are toasts at the top right, under the window buttons, never above the bar. Up to three stack, 12 px of each older one peeking out above the newest, and spring apart into a list under the pointer.
- The line that says what an agent is doing shimmers while it works (2 s a sweep) and swaps to the next step in 0.15 s, up and out, in from below. Reduce motion turns both off.
- Confirmations over the whole window are one compact solid card on a dimmed window, with full-width buttons.
- A permission request sits above the message box as one inset card: the tool, its command in a code box, the rule it would add, then Deny, Always allow and Allow as words with their keys. Allow is the orange one. Questions and plans are cards in the same place.
- A failed chat shows a strip with the cause, Retry last message and Show log.
- The stats row under the message box has context %, tokens, time, and the pull request with its CI state. In Console it is the last row inside each pane. In a short window it moves into the header.
- For an external session that is still running, the input is disabled with the reason shown. Once idle, sending resumes it inside Nova.

**Hover card** (glass, beside the cursor): title, model, effort, folder and status, then only what has been reported: context %, tokens, time, files changed with lines added and removed, the tasks in progress or the latest steps, number of subagents. A pending permission request appears here too, with the same three buttons.

**Keyboard**: `/` opens the prompt bar, Escape closes. Tab and Shift+Tab move focus through the bar and the open card; the focused control gets a thin orange ring 2 px outside it, with corners that follow its own. `Alt+N` and `Alt+Shift+N` select the next and previous agent, Enter opens the selected one, `Alt+Z` shows or hides the open card's history, `Alt+U` goes to the next agent that needs you. Arrow keys orbit, `+` and `-` zoom. Settings > Hotkeys lists every key in groups and can change each.

**Window**: frameless and resizable, small custom minimise, maximise and close controls, top strip drags the window. Close hides to the tray. Quit asks first if agents are running.

**Alerts**: toast, taskbar flash and a sound for `needs permission` and `finished`; clicking the toast focuses that strand. Each kind can be turned off, and quiet hours or a full-screen app hold them back.

## Left out

AI-written summaries of each agent (the card shows the agent's own latest text).
