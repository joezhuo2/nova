# Changelog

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
