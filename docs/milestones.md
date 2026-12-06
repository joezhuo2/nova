# Nova: milestones

Each milestone ends in something runnable and is released when it lands.

## M0. Spikes

Answer the unknowns before building on them. Output: a short findings note per spike.

1. Drive `claude -p` over stream-json in both directions: send a prompt, send a follow-up, receive a permission request and answer it, see subagent events, change model or mode mid-session.
2. Find a working source for the 5h and 7d usage numbers.
3. Open a wgpu window with HDR and bloom and draw one strand that matches the reference look.
4. Tell a running external session from an idle one using only its transcript files.

Exit: each spike has a yes, or a chosen fallback from [risks.md](risks.md).

## M1. Scene

Window, orbit camera with eased zoom, star field, nucleus, strands driven by fake data, cursor push and star lens, adaptive frame rate.

Exit: 30 fake strands hold display refresh rate; RAM and CPU measured against the 50-120 MB and 1-3% estimates.

## M2. Agent core

State model, CLI driver, transcript watcher, per-strand numbers, usage reader. No UI.

Exit: fixture tests pass; a command-line debug mode prints live agent state for a real session.

## M3. UI kit, bottom bar, prompt bar

Text rendering and input, glass panels, popups, eased lists. Bottom bar with usage, folder picker, model, effort and mode. Nucleus click and `/` open the prompt bar; Enter spawns a real agent and releases its strand.

Exit: an agent can be launched in a chosen folder with a chosen model, effort and mode, entirely from the app. Decision gate: if the custom UI kit has overrun badly, switch the UI layer to egui here.

Done. The custom kit is kept: it came to about 900 lines with tests on `glyphon` and held the frame cost of the bare scene. The native folder dialog was not exercised in the scripted check; recent folders were.

## M4. Inspect and talk

Picking, hover card, tip labels, alert glow, pulse on tool calls, length from context, subagent branches. Strand click opens the aimed prompt bar with expandable Messages, Tool calls and Files. Permission requests answered from the card.

Exit: a full task with a subagent and a permission prompt can be followed and steered without leaving Nova.

Done. Checked with a scripted run against a real agent: the permission was allowed from the aimed bar, the subagent branched off its parent, and a follow-up message was sent. Left for later: the bottom bar does not yet show or change the aimed agent's model and mode, selecting a strand does not move the camera, the error glow blinks like the permission glow, and hidden tip labels disappear at once instead of fading.

## M5. External sessions and lifecycle

External sessions as strands, resume when idle, folder clusters with labels, 10-minute fade, rebuild on launch.

Exit: a session started in a terminal appears within a few seconds, and can be resumed once idle.

Done. Checked against the real `~/.claude`: running terminal sessions showed up as strands with their folder labels, and a finished headless session was resumed from its strand (the fork answered and kept the old history). Not checked: resuming a session that is idle in an open terminal, and a full 10-minute fade to removal (covered by tests only). Left for later: a remote (ssh) session is listed but cannot be resumed because its folder is not on this machine, folder directions can land close together, and a resumed session starts a new strand rather than continuing the old one.

## M6. Desktop integration

Frameless chrome, tray, toasts, taskbar flash, settings file, AccessKit tree and full keyboard navigation, job object cleanup, release build, installer, GitHub release.

Exit: installed build survives a day of normal use with no orphaned `claude` processes.

Built, not yet released. Checked by running the release build: the frameless window with its controls, the F6 focus ring and a picker opened from the keyboard, and the job object (a forced kill of Nova ended the spawned `claude` and all its children). Not checked: toasts and the tray menu by hand, a screen reader against the AccessKit tree, the installer (it is built only by the release workflow, which has not run), and a day of normal use. Left for later: Windows 11 snap layouts on hover over maximise, a second launch opens a second Nova instead of showing the first, and toasts cannot open Nova once it has quit.
