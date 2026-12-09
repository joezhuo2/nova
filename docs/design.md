# Nova: design

Nova is a native desktop app that shows every working Claude agent as a strand of light leaving an orange nucleus. Visual reference: https://jobhunt.asmcleod.com/. Repo: https://github.com/joezhuo2/nova.

## Decisions

| Topic | Decision |
|---|---|
| Stack | Native Rust, wgpu, fully custom UI (no egui, no webview) |
| Platform | Windows 11 first; OS-specific code kept behind one module |
| Agents shown | Agents Nova spawns, plus Claude Code sessions started elsewhere |
| External sessions | Read-only; once idle they can be resumed inside Nova |
| Background | Near-black space, very small white stars as on the reference |
| Camera | Full orbit: drag to orbit, scroll to zoom, both eased |
| Cursor | Pushes nearby strands aside on a soft spring; star field lenses around it |
| Strand colour | Model, warm to cool by tier |
| Strand length | Context window used |
| Strand pulse | Light travels along it on each tool call |
| Strand tip | Label with title and status; glows when the agent needs you or failed |
| Subagents | Thinner strand branching off the parent where it was spawned |
| Layout | Strands clustered by project folder |
| Finished agents | Dim steadily and dissipate after about 10 minutes |
| Nucleus | Click opens the prompt bar; pulses with total activity; cools toward red as the 5h limit fills; flares on launch |
| `/` key | Opens the same prompt bar prefilled with `/` and command autocomplete |
| Strand click | Centred bar aimed at that agent, expandable to history, tool calls and files |
| Permissions | Asked on the strand; mode picker in the bottom bar |
| Window | Frameless, tray icon, close hides to tray |
| Alerts | Windows toast and taskbar flash |
| Rendering cost | Adaptive frame rate |
| Restart | Agents keep running while hidden; after a quit, recent sessions are rebuilt from transcripts |

## Scene

- **Stars**: a few thousand points, about one pixel, varied brightness. They shift radially away from the cursor (gravitational lens), strongest within about 120 px.
- **Nucleus**: white-hot centre fading to orange `#FF7A1A`, with bloom. Breathing rate follows the number of working agents. Hue moves toward red as the 5h usage rises. A short flare plays when a strand is released.
- **Strand**: a bundle of about seven fine filaments following one curve, additive blending, so it reads like the reference. It drifts slowly on its own.
- **Colours**: Fable gold `#FFD36B`, Opus orange `#FF8A3C`, Sonnet pale blue `#9CC4FF`, Haiku ice white `#EAF4FF`, unknown model grey `#8A8F98`. The model name is also in the tip label and hover card, so colour is never the only cue.
- **Length**: from a minimum to a maximum as context goes 0 to 100%.
- **Pulse**: one bright packet runs nucleus to tip per tool call. A waiting agent is still.
- **Tip label**: short title and status (`working`, `waiting`, `needs permission`, `done`, `error`). Labels behind nearer ones fade out.
- **Alert glow**: the tip blinks amber for a permission or input request, red for an error.
- **Subagent**: forks from the parent at the parent's length at spawn time, thinner, in its own model colour.
- **Folder clusters**: each folder owns a stable direction on the sphere; its strands leave within a cone around it, with a faint folder label.
- **Fade**: when an agent ends its strand loses brightness over 10 minutes, then is removed. Interacting with it resets the fade.
- **Motion**: every spring is critically damped (no overshoot). Scroll input sets a target; the shown value eases toward it. The same easing drives camera zoom and list scrolling. Interface tweens use three durations on one ease-out curve: 120 ms for hovers, presses and fades, 200 ms for menus, tabs and small moves, 320 ms for folds and panels.
- **Type**: Inter for text, in medium for labels; Literata for titles, the closest open fonts to the Claude app's sans and serif; Cascadia Mono for code and file paths. Both bundled fonts ship with the app, and so do the icons: Nova Icons, a subset of Microsoft's Fluent UI System Icons (MIT) mapped onto the Segoe codepoints, which draws wherever the Segoe icon fonts are missing. Markdown prose reads at 1.5 leading, interface rows at 1.3.

## Interface

**Bottom glass bar** (blurred scene behind, thin highlight border):

`5h 35% ⟳ 2h15m | 7d 18% ⟳ 3d9h | [folder] halo | Fable 5.2 | High | Auto`

- Usage: percentage and time to reset for the 5h and 7d windows.
- Folder: monochrome icon and folder name, or `none`. Click opens the native folder picker and a recent-folders list. With no folder, new agents run in a per-agent scratch directory under Nova's data folder.
- Model: click opens a list (Fable 5.2, Opus 5.5, Sonnet 5.5, Haiku 5.5).
- Effort: click opens a list of the levels the CLI accepts.
- Mode: Auto, Manual, Accept Edits, Plan.
- The bar sets defaults for new agents. While a strand's bar is open it shows and changes that agent's values.

**Prompt bar** (centred):

- Opens on nucleus click (empty) or on `/` (prefilled, with autocomplete of slash commands and skills). Enter releases a new strand. Escape closes.
- Opens on strand click, aimed at that agent, with a chip showing its title and colour. Enter sends a message to it.
- Expand (chevron or Tab) shows tabs: Messages, Tool calls, Files. Lists scroll with easing.
- For an external session that is still running, the input is disabled with the reason shown. Once idle, sending resumes it inside Nova.

**Hover card** (glass, beside the cursor): title, model, effort, folder, status, context %, tokens, duration, files changed with lines added and removed, the last five steps, number of subagents. A pending permission request appears here with Allow and Deny.

**Keyboard**: `/` opens the bar, Escape closes, Tab and Shift+Tab cycle strands, Enter opens the selected strand, arrow keys orbit, `+` and `-` zoom.

**Window**: frameless and resizable, small custom minimise, maximise and close controls, top strip drags the window. Close hides to the tray. Quit asks first if agents are running.

**Alerts**: toast and taskbar flash for `needs permission` and `finished`; clicking the toast focuses that strand. Each kind can be turned off.

## Left out

Sound, a per-model colour editor, AI-written summaries of each agent (the card shows the agent's own latest text), a history browser beyond the 10-minute fade, macOS and Linux builds, a concurrency cap.
