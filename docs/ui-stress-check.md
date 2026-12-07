# UI stress check, 2026-12-07

A check of the running app for elements that cover or clip other text when hovered, expanded or otherwise used, for inconsistent or cramped text padding, and for other bugs and missing quality-of-life features.

## How it was run

- Four testers drove a real build in `--demo` mode with `--script`, captured the window, and looked at the captures. A finding counts only if it was seen in a capture (or in the crash output).
- Areas: scene and bottom bar (`sc`), chat panels (`ch`), new-agent prompt and cards (`ov`), padding measurements (`pd`).
- Window sizes: 1280x840 (the minimum), 1920x1200 and 2560x1600 physical pixels at UI scale 2. All pixel numbers below are physical; halve them for logical pixels.
- Each repro is a script for `nova --demo --script "<script>"`. The script step `dump` prints the controls on screen.
- The first pass ran on Open Sans and Lora; fixes and the padding recheck ran on Inter and Literata.

Status values: **fixed** (with the commit), **open** (not fixed, with the reason), **listed** (a missing feature, not built in this pass).

## Cards and new-agent prompt (`ov`)

| Id | Kind | Severity | Finding | Repro | Status |
|---|---|---|---|---|---|
| ov-1 | bug | high | A non-ASCII character at the start of a word (emoji, CJK, curly quote) crashes Nova in the new-agent prompt and the chat field: `bar.rs:403` slices `text[i + 1..]` inside a multi-byte character. | `wait:120;text:ok 😀` | fixed d36d55e |
| ov-2 | overlap | medium | At the minimum window the slash menu starts at y 17 and covers Minimise, Maximise and most of Close. | `wait:120;text:/;wait:60` at 1280x840 | fixed 6d91268 |
| ov-3 | overlap | medium | At the minimum window an 8-line new-agent prompt grows 20 px over the bottom bar, and the "Hover tooltips off" notice draws under the card. | 8 lines with Shift+Enter, then `alt:h`, at 1280x840 | fixed efa2e68 |
| ov-4 | overlap | medium | Slash menu descriptions are cut mid-letter at the menu's right edge with no ellipsis. | `wait:120;text:/;wait:30;move:0.5,0.2;wheel:-40` | fixed 1657ea3 |
| ov-5 | overlap | medium | Session list titles are clipped mid-letter about 12 to 19 px before the folder name, worse at the minimum window ("Review the auth middl"). Same as pd-2. | `wait:120;click:Session list;wait:90` | fixed 6a582fc |
| ov-6 | overlap | medium | "Back to top" covers the last session row's folder name ("lumen-"). | `click:Session list;wait:60;move:0.2,0.5;wheel:-20` at 1280x840 | fixed 6a582fc |
| ov-7 | overlap | medium | A long Claude settings entry (env value) is drawn through its remove X with no ellipsis. | `click:Claude settings;wait:60;move:0.5,0.4;wheel:-40` | fixed 632c7fd |
| ov-8 | bug | medium | Settings > Accounts: the first row always has the hover fill, so two rows can be lit at once. | `click:Settings, Ctrl;wait:60;click:Accounts, Ctrl;wait:30;move:0.5,0.25` | fixed b41c9e2 |
| ov-9 | bug | medium | Number fields append typed digits to the old value ("10" becomes "109999") instead of replacing it. | `click:Settings, Ctrl;wait:60;click:Finished strands;wait:20;text:9999` | fixed b301d98 |
| ov-10 | bug | medium | Escape never closes the session list, and with Settings and Sessions both open two Escapes leave Sessions open. | `click:Session list;wait:40;key:Escape` | fixed 28c50fd and 741c51d |
| ov-11 | overlap | medium | A card opened later can sit behind an earlier one: Sessions opens under Settings and loses its Recent button and folder column. | `click:Settings, Ctrl;wait:40;click:Session list;wait:60` | fixed 28c50fd and 741c51d |
| ov-12 | bug | medium | After F6, arrows and Tab move only among folder, model, effort and mode; the session list, usage rings, gear, `{}` and tasks buttons cannot be reached by keyboard. | `key:F6` then `key:ArrowRight` x6 | fixed 1fd19ba |
| ov-13 | qol | medium | One click on a Claude settings value chip rewrites the real `~/.claude/settings.json` at once, with no confirm or undo, also in demo mode. The save keeps key order but not the file's formatting. | `click:Claude settings;wait:60;move:0.701,0.141;down;up` | fixed 63d7eda (demo mode never writes the file) and f347cc6 (a change shows "Saved settings.json" with Undo); the save still does not keep the file's formatting |
| ov-14 | padding | medium | Settings, Claude settings and Background tasks cards have a fixed height: rows are cut in half ("Most strands", "Terminal tab", the "Deny" heading) while about 340 px stays empty above the bar; at the minimum window Settings shows 4 of 9 rows; short tabs leave about 300 px of empty card. Same as pd-1. | `wait:200;click:Settings, Ctrl;wait:150` | fixed efa2e68 |
| ov-15 | padding | low | Cards sit 1 to 2 px from the window top at 1920x1200 (93 px at 2560x1600, 117 px at the minimum), and Settings is 878 px wide against 958 for Claude settings. | same as ov-14 | fixed efa2e68 |
| ov-16 | overlap | low | Settings row hints cover neighbours: "Press the new keys, Esc cancels" covers the tab strip while a hotkey is captured, and the number field hint covers "Launch at login" while typing. | `click:Settings, Ctrl;wait:60;click:Finished strands;wait:20;text:9` | fixed b301d98 |
| ov-17 | padding | low | The file drop box insets its text 13 px against the card's 27 px. (The caret sitting on the first letter of a placeholder was also reported; that is the usual caret position and is left alone.) | `wait:120;text:a;hoverfile;wait:60` | fixed f253ff3 (inset) and edb00c8 (rounded dashes) |
| ov-18 | qol | low | A prompt taller than six lines and a slash menu longer than eight rows give no scroll hint; ArrowUp on the first slash row does not wrap. | `text:/` | fixed bbf561a |
| ov-19 | qol | low | A slash filter with no matches makes the menu vanish instead of saying so. | `text:/zzzzqq` | fixed b326432 |
| ov-20 | qol | low | The session search field has no clear button; "No sessions match" starts at x 40 while the title starts at 48 and the field text at 104. | `click:Session list;wait:40;text:zzzz` | fixed 4ea83b4 |
| ov-21 | padding | low | The Claude settings add-rule field uses the proportional font while the rules above it are monospace. | `click:Claude settings;wait:60` then click an add field | fixed 473d61b |
| ov-22 | qol | low | Clicking the usage rings does nothing beyond the hover tooltip. | `click:5h` | fixed 1fd19ba |

Checked and fine: new-agent prompt wrapping of long and unbroken text, its header at all sizes, the drop zone, two thumbnails plus a path; slash menu at 1920 and 2560 with keyboard and wheel scrolling; Settings tab switching, hotkey capture, swap and restore, account name field scrolling, New agents toggles; Background tasks rows, ellipsis and output view; sessions filter, sort and empty state; the usage tooltip at every size; startup and Alt+H notices; click-outside and Escape on Settings and Background tasks; Settings over a pinned chat; F6, Enter and arrows inside the folder and mode menus; reduced motion; the 2560x1600 window.

Could not reach in demo mode: AskUserQuestion and plan-review cards, rewind and checkpoints, update and login notices, the environment variables and accounts folder rows (they open Explorer), the API key prompt (a Windows credential prompt), and the Claude settings remove X (it writes the real file).

## Padding measurements (`pd`)

Measured before the font swap. Insets marked (font) depend on the font's ascent and descent.

| Container | Left | Right | Top | Bottom | Row pitch | Notes |
|---|---|---|---|---|---|---|
| Bottom bar | 28 | 30 | 8 | 7 | items 40-52 apart | items centred within 1 px |
| Bar picker buttons | 20-22 | 22 | | | | symmetric |
| Folder, Model, Mode menus (rows 284 wide) | 12 + 22 | 11 | 12 | 10 | 60 | 9 above the bar border |
| Effort menu (rows 970 wide) | 10 + 23 | 12 + 13 | 12 | 10 | 60 | pd-5 |
| Card ⋯ and diff chip menus | 11 + 21 | 10 + 22 | 12 | 11 | 60 | 16 below the anchor |
| Slash menu | 12 + 22 | 11 | 11 | 11 | 60 | 18 above the prompt |
| Tooltip | 19 | 19 | 15 (font) | 13 (font) | | 3 above the bar border, pd-4 |
| Hover card | 24 | 25 | 33 (font) | 32 | 37-40 | |
| Chat card | 27-28 | 25 to button, 46 to chevron ink | 28 (font) | 30 (font) | | pd-11 |
| Chat tabs | 22 | 21-23 | | | | 52 tall |
| History card | 22 | 20 | 22 | 22 | | user messages indented 44 on purpose |
| Tool-call rows | 22 | | 23 | 22 | 42 | pd-7 |
| Files rows | 22 | | 15 | 15 | 42 | columns aligned |
| Permission row | 27 | 25 | | | Allow to Deny 16 | |
| Settings card | 15 + 14 | 27 | 27 (font) | clipped | 64 | pd-1 |
| Settings tabs | 21 | 21 | | | | 48 tall, pd-9 |
| Value chips | 16-18 | 16-17 | 12 | 12 | | |
| Accounts rows | 548 (active 593) | 13 | | | 64 | pd-8 |
| Claude settings card | 15 + 12 | 27-30 | 27 (font) | 45 | 64 | |
| Sessions card | 25 title, 16 row | 24 chip, 33 folder | 43 (font) | 22 | 60 | pd-2 |
| Tasks card | 29 | 25 | | | 64 | |
| Task output box | 16 | | 17 (font) | | | |
| Terminal box | 14 | | 8 (font) | | | pd-12 |
| Diff view | chips 19-20 | 21-22 | | | chip gap 12 | tree rows 45 tall |
| New-agent prompt | 28 | 28-30 | 28 (font) | 28-30 | | holds at the minimum window |

| Id | Severity | Finding | Repro | Status |
|---|---|---|---|---|
| pd-1 | medium | Same as ov-14 and ov-15: cards hug the window top, cut their own rows and leave an empty band above the bar. | `wait:200;click:Settings, Ctrl;wait:150` | fixed efa2e68 |
| pd-2 | medium | Same as ov-5: session titles cut mid-letter 19 px from the folder name. | `wait:200;ctrl:b;wait:150` | fixed 6a582fc |
| pd-3 | low | Diff line numbers start 0 to 1 px from the left edge of the added-line highlight. | open a chat, `click:Show history;ctrl:4` | fixed 8b531c8 |
| pd-4 | low | Bar tooltips end 3 px above the bar border; bar menus keep 9 px and card menus 16 px. | `wait:200;move:0.635,0.937;wait:150` | fixed 83da011 |
| pd-5 | low | The Effort menu is 970 px wide against 284 for the other pickers because the Max warning is inline, and it ends 12 px from the window edge; in the Max row the text is 13 px from the right edge against 23 on the left. | `wait:200;click:Effort;wait:90` | fixed 17533ac |
| pd-6 | low | Menu descriptions do not line up in a column: slash menu starts spread over 122 px, the card ⋯ menu over 151 px, the diff source menu over 61 px. | `wait:200;text:/;wait:150` | fixed 1657ea3 and b6566b5 |
| pd-7 | low | Tool calls arguments start at 444, 444, 429 and 442 instead of one column. | open a chat, `click:Show history;ctrl:2` | fixed c61737f |
| pd-8 | low | Settings > Accounts: the active row's check pushes its label to x 593 while the other rows start at 548. | `click:Settings, Ctrl;wait:60;ctrl:4` | fixed b8d7506 |
| pd-9 | low | Tab heights differ: chat tabs and diff chips are 52 tall, Settings tabs and the Claude settings "User" chip 48. | | fixed d57535f |
| pd-10 | low | Hit targets under 28 logical px tall: diff tree rows 45, sessions sort chip 44, "Show the thinking" 34, Settings tabs 48, task stop buttons 52x48. | | fixed 60da78f and c1484ea |
| pd-11 | low | The last header icon's ink sits 46 px from a card's right border against 27 to 29 px for the leading dot on the left (chat, Settings, Claude settings, Tasks). | | fixed 640c1ba |
| pd-12 | low | The Terminal tab has the tightest inset in the app: text 14 px from the left and 8 px from the top, caret 1 px below the box top. | open a chat, `click:Show history;ctrl:5` | fixed 2862f7d |
| pd-13 | low | Code blocks are indented 20 px but their card is not visible against the history card, so the indent reads as a stray offset. | open the first chat, `click:Show history` | fixed 2648857 |

Checked and fine: bar centring and insets at all three window sizes; folder, model and mode menus; the hover card; strand label gaps; chat card insets; history card at 22 px on every side; permission buttons; Settings 64 px row pitch; value chips; the new-agent prompt at 28 px with a 200-character unbroken string at the minimum window; tasks rows; window chrome.

Could not reach: the empty-scene hint (demo always has agents), the diff comment box, long real titles in the chat header.

## Scene and bottom bar (`sc`)

| Id | Kind | Severity | Finding | Repro | Status |
|---|---|---|---|---|---|
| sc-1 | overlap | high | The bottom bar never truncates: a long folder or model name pushes it past both window edges, so at the minimum window the session list, usage, gear, `{}` and tasks buttons are off screen (x -570 to 1849 in a 1280 px window). A 33-character folder name already fills the minimum width with 7 px margins. | `wait:60;dump` at 1280x840 with a long `folder` and `model` in config | fixed 5b3b1a9 |
| sc-2 | overlap | high when crowded | Strand and folder labels are hard to read where strands or the nucleus glow pass behind them; the only backing is a 1 px shadow. With 40 or 150 strands several labels are almost illegible; with the nine demo agents a strand still crosses five labels. Reduced motion keeps the overlap in place. | `--demo --strands 40`, `wait:300` | fixed fd301dd (wider soft dark halo round the glyphs, no plate) |
| sc-3 | overlap | medium | A long folder name in the folder menu is cut at the menu edge with no ellipsis; the right inset is 15 px against 32 px on the left. | `wait:60;click:Folder for new;wait:300` at 1280x840 with a 130-character `recent` entry | fixed fe4caf0 |
| sc-4 | overlap | medium | With a picker menu open, hovering the next bar button draws its tooltip over the menu ("Model for new agents" covers "No folder"). | `wait:60;click:Folder for new;wait:100;move:0.465,0.9367;wait:600` | fixed fe4caf0 and 0caf1b0 |
| sc-5 | bug | medium | After zooming in, Tab selects strands whose tip is off screen: the card is clamped into a corner pointing at nothing and the camera does not move. | `wait:30;text:++++++;wait:150;key:Tab` x7 | fixed 80fc0f5 |
| sc-6 | bug | medium | `max_strands = 3` hides the agents that need permission or are in error, shows no count of hidden agents, and leaves a folder label with no visible strand. | `wait:250;dump` with `max_strands = 3` | fixed 62245cf and 55f73cb |
| sc-7 | qol | medium | Same as ov-12: F6 focus reaches only the four pickers, and `{}` has no hotkey, so it cannot be opened from the keyboard. | `key:F6` then `key:ArrowRight` x6 | fixed 1fd19ba |
| sc-8 | overlap | low | A bar button's tooltip comes back after the click and overlaps the panel it opened (session list, `{}`, tasks). | `wait:60;click:Session list;wait:300` at 1280x840 | fixed fe4caf0, 0caf1b0 and 4509947 |
| sc-9 | overlap | low | Ctrl+B with the folder menu open leaves the menu on top of the session list. | `wait:60;click:Folder for new;wait:100;ctrl:b;wait:200` | fixed fe4caf0 and 0caf1b0 |
| sc-10 | overlap | low | The hover card can sit about 3 px under another strand's label. | hover "Tidy the reading" | open |
| sc-11 | overlap | low | The selection ring (radius 18 px) touches the label's first letter and the card corner covers the bottom of the ring. | `wait:60;key:Tab;wait:300` | open |
| sc-12 | padding | low | The in-progress todo orb in the hover card is about 30 px wide against 22 px for the other status icons and starts 5 px left of their column. | `wait:120;strand:Add rate;wait:150` | fixed 2c0db9c |
| sc-13 | overlap | low | The "Deny (Ctrl+N)" tooltip hangs about 34 px past the hover card's right border, and Allow and Deny barely change on hover. | hover "Review the auth", then the Deny button | open (low): tooltips do not know which card or header their button sits in |
| sc-14 | bug | low | Labels pop in and out as strands sway, and some agents have no label most of the time ("Write the bucket tests"); an on-screen strand near the window top loses its label after one zoom step. | idle scene; `wait:30;text:+;wait:200` at 1280x840 | open |
| sc-15 | padding | low | A folder label can sit about 10 px from the window top, level with the chrome buttons. | `--demo --strands 150` at 1280x840 | fixed adfce09 |
| sc-16 | qol | low | The bar re-centres on every value change, so every control moves (High to Extra high moves the session list button 34 px). | `alt:e` | listed |
| sc-17 | bug | low | Bar tooltips are inconsistent about shortcuts: "Background tasks (4 running)" leaves out Ctrl+J. | hover the tasks button | open |
| sc-18 | bug | low | `hover_tips = false` (Alt+H, "Hover tooltips on or off") hides strand cards but not tooltips. | config `hover_tips = false`, hover the Model button | open |
| sc-19 | padding | low | Picker menus mix title case and sentence case ("Accept Edits" against "Extra high", "No folder"). | `click:Permission mode` | fixed 58117d8 |
| sc-20 | overlap | low | Same as ov-5. | | fixed 6a582fc |
| sc-21 | qol | low | Minimise, maximise and close have no tooltips, and nothing on screen says Close hides to the tray. | hover the chrome buttons | listed |
| sc-22 | qol | low | The folder menu shows only basenames with no full path and no mark on the current folder, and 6 of 15 recents with no hint of the rest. | `click:Folder for new` | listed |
| sc-23 | qol | low | Strand hover cards are off while the session list is open. | `ctrl:b`, hover a strand | listed |
| sc-24 | qol | low | Subagent hover cards do not name their parent and show zero stats. | hover a subagent strand | listed |

Checked and fine: hover cards for all nine agents and three subagents, at the right edge and top-right corner, above the bar in a 2560x840 window and at the minimum size with 40 strands; the permission card's Allow and Deny row; labels under an open card or panel are hidden, not drawn through it; Tab, Shift+Tab and Escape; bar tooltips clamp inside the window at both ends; model, effort and mode menus at the minimum width; the folder menu with 15 recents; CJK and emoji in the bar and menus; tall, wide, full and minimum windows; reduced motion layout.

Could not reach: the empty scene and `empty_hint`, long or CJK agent titles (demo titles are fixed), the signed-out and update bar buttons, maximised geometry.

Other missing features noted: no Stop button on a working agent's hover card; folder labels have no full-path tooltip; tip labels are cut at 32 characters mid-word.

## Chat panels (`ch`)

"Open a chat" below means `wait:240;key:Tab;key:Enter;wait:60`.

| Id | Kind | Severity | Finding | Repro | Status |
|---|---|---|---|---|---|
| ch-1 | bug | high | Same as ov-1: a word starting with a non-ASCII character crashes Nova in the chat field too. | open a chat, `text:hello 中` | fixed d36d55e |
| ch-2 | overlap | high | The slash menu in a chat only opens above the panel: with history expanded it shrinks to one row, with the panel near the window top it vanishes, and at 1280x840 it covers Minimise and Maximise, while 300 to 870 px below go unused. | open a chat, `click:Show history;wait:60;text:/` | fixed fe4caf0 and 79672a0 |
| ch-3 | overlap | high | With the panel near the window bottom the card ⋯ menu still opens downward and only "Git" is on screen. | drag the panel to the bottom-right, `click:Git, terminal` | fixed fe4caf0 and 79672a0 |
| ch-4 | bug | high | The Git item in the ⋯ menu closes the menu and opens nothing (pointer click and accessibility click). | open a chat, `click:Git, terminal;wait:60;move:0.566,0.585;down;up` | fixed 2b11167 |
| ch-5 | overlap | high | A chat panel can be dragged or resized over Minimise, Maximise and Close; it clamps to the top-right with no margin and hides all three. | open a chat, drag the header to `move:1.0,0.0` | fixed 250b523 |
| ch-6 | overlap | medium | A chat panel can be dragged over the bottom bar and hides most of its controls; the panel border sits flush on the window edge. | open a chat, drag the header to `move:1.0,1.0` | fixed 250b523 |
| ch-7 | bug | medium | An unsent draft in an unpinned chat is lost: clicking a pinned panel closes the unpinned one without warning and reopening it shows an empty field. | pin a chat, open a second, type, click the pinned one, reopen the second | fixed ff418af |
| ch-8 | overlap | medium | The selected strand's ring draws on top of the slash menu and of panel bodies. | open a chat, `text:/;wait:120` | fixed edd5f46 |
| ch-9 | overlap | medium | The rewind button's tooltip covers the open rewind menu, and the menu reaches x 1906, past the panel's right edge (1598), over the header buttons. | open a chat, `click:Show history;wait:60;move:0.5,0.3;wheel:40;wait:60;click:Rewind to before` | fixed fe4caf0 and 0caf1b0 |
| ch-10 | overlap | medium | At narrow panel widths the header title and the stats line are cut mid-letter with no ellipsis (the title is shortened by character count, not width). | resize a chat to its minimum width | fixed 283435a |
| ch-11 | overlap | medium | The split diff cuts code lines mid-token at the pane edge with no ellipsis, wrap or horizontal scroll. | open a chat, `click:Show history;ctrl:4` with `diff_split = true` | fixed 41e90ba (falls back to unified when too narrow, ellipsis on lines that still do not fit) |
| ch-12 | bug | medium | A dropped image file goes in as path text that wraps after "C:", with no thumbnail; in the new-agent prompt the path is glued to the text before it ("xC:\Users\..."). | `dropfile:<a .png path>` over a chat | fixed 294b696 (separating space); thumbnails do appear for an image path that exists |
| ch-13 | bug | medium | The diff file search says "No files match" but the pane still shows the previous file's diff; the field has no clear button. | Diff tab, `click:Search the changed files;text:zzzz` | fixed 910dea8 and 545d1e2 |
| ch-14 | bug | low | A working agent's latest user message starts 46 px to the right (space kept for a thinking orb that is not drawn). | open the first chat, `click:Show history`, scroll to the top | fixed 4f34663 |
| ch-15 | bug | low | A code block's card border and copy button disappear once more than 12 px of the card is scrolled out, so the code floats like prose. Likely the cause of pd-13. | open the first chat, `click:Show history` | fixed 2648857 |
| ch-16 | bug | low | The ⋯ button's label promises "export" but the menu has no Export item (it needs a transcript). | open a chat, `click:Git, terminal` | fixed 6d67877 |
| ch-17 | padding | low | Same as the caret note in ov-17; left alone. | | fixed f134993 |
| ch-18 | padding | low | The drop zone over a chat has square corners inside a 24 px radius panel, text 15 px from the dashed line, and the box 11 to 12 px from the panel border. | open a chat, `hoverfile` | fixed edb00c8 |
| ch-19 | padding | low | The Terminal tab and the task output pane use a flat mid grey (about #4a4a4a) that no other container uses, with text 12 px left and 8 px top. With pd-12. | open a chat, `click:Show history;ctrl:5` | fixed 2862f7d |
| ch-20 | bug | low | Same as ov-14: Background tasks says "4 running" and shows 3 rows. | `click:Background tasks` | fixed efa2e68 |
| ch-21 | overlap | low | The "Deny (Ctrl+N)" tooltip sits over the header's pin and chevron buttons; "Comment on this line" covers diff lines the same way. | open "Review the auth middleware", hover Deny | open (low): tooltips do not know which card or header their button sits in |
| ch-22 | padding | low | Adjacent emoji in the message field show gaps of about 12 px. | `text:a😀🎉 b` mid-word | open: the gap is the fallback emoji font's own advance |
| ch-23 | bug | low | The Terminal tab starts in Nova's own folder when the agent's folder does not exist, while the menu says "In orbit-api"; a real PowerShell starts even in demo mode. | open a chat, `click:Show history;ctrl:5` | fixed 225518d and 58e19a2 |
| ch-24 | qol | medium | Line-comment mode in the diff looks like the normal message field after the first keystroke: the only cue is the placeholder, and the target line is not marked. | Diff tab, click a line's gutter, type | fixed 96ef8a5 |
| ch-25 | qol | low | After Escape closes a chat, focus does not return to the pinned panel, and pinned panels have no close button. | pin a chat, open a second, `key:Escape` twice | listed |
| ch-26 | qol | low | A new chat opens 28 px right and 20 px up from a pinned one and hides almost all of it, even at 2560x1600. | pin a chat, open a second | listed |

Checked and fine: header spacing at 1920 and 2560; all five history tabs, Ctrl+1 to 5 and the pill insets; history hugging short content; wheel scrolling to both ends; thinking show and hide; Markdown bold, inline code, lists and tables; copy and rewind chips and the Copied morph; the message field with a long line, a long unbroken word and the six-line cap; accents mid-word; the permission row, also at minimum width; done, error and subagent chats; the working beam; corner drags stay inside the window; resize to minimum and maximum; Escape and rapid open and close; stacked panels do not show through each other; the card menu in its normal position; unified diff, its source menu and comment gutter.

Could not reach: the Stop button (live agents only), the statusline and Export (need a transcript), image thumbnails, long titles and CJK inside history, pending-edit review, "Send N comments", plan and AskUserQuestion cards, the Git submenu (blocked by ch-4).

Other missing features noted: no scrollbar or fade on history tabs, the six-line field or squeezed menus; no jump-to-latest control in chat history; Allow and Deny hotkeys appear only in tooltips; no Retry on an errored agent; no link from a subagent to its parent.

Side effects of the test run in demo mode, worth guarding: Copy buttons write to the real clipboard, the Terminal tab starts a real shell, and the Claude settings card writes the real `~/.claude/settings.json` (ov-13).

## Owner requests and new features

These were asked for during the pass and are not findings. Each was checked on the merged build by a separate verifier.

| Id | What | Result |
|---|---|---|
| R1 | A collapsed chat shows the step its agent is on, or its last tool call, above the stats line with the thinking orb in front | pass in every agent state, at 1280x840 and 1920x1200; the row is absent when history is open. Not reachable in demo: a step long enough to need the ellipsis, and an agent with no step |
| R2 | Drop boxes have rounded dashed corners | pass over a chat and in the new-agent prompt |
| R3 | A subagent strand blends from its parent's colour and stays attached while hovered | at rest and when selected: pass. Hovered: failed in verification (the child folded into a stub), fixed in f29dae9 and rechecked |
| R4 | The strand limit holds while strands draw in with a fade time of 0 | pass with limits 1, 3 and 5; agents that need permission or are in error stay |
| R5 | Inter for text and Literata for titles | pass; digits are tabular. A hyphen was set as wide as a digit ("field - notes"), fixed in 1db380c |
| F1 | #74 strand colour per model family in Settings > General | pass; saved as `[strand_colors]` |
| F2 | #76 Cursor trail switch | pass, flips live |
| F3 | #78 Settings search | pass at all three sizes. Fixed after verification: no tab stays highlighted while results are listed (7c22582) |
| F4 | #79 `Alt+F` cycles the folder for new agents | pass; rebindable in Settings > Hotkeys |

## Verification pass

Three verifiers who had not made the fixes drove the merged build and judged each fixed row and each request from their own captures: 81 passed, 9 failed and 1 could not be reached in demo. All 9 were fixed and rechecked on a new build.

| Id | What failed | Fix |
|---|---|---|
| pd-6 | Scrolled slash menu rows with long names pushed their description right | b6566b5: names are cut to a shared column |
| sc-8 | The tooltip came back after a click that opened a card | 4509947 |
| ch-2, ch-3 | Menus opened over the bottom bar, and a chat's slash menu cut its stats line in half at 1280x840 | 79672a0: menus count the room down to the bar |
| ch-13 | The diff file search had no clear button | 545d1e2 |
| ch-23 | A real shell still started in demo mode | 58e19a2 |
| R3 | A hovered subagent strand folded into a stub | f29dae9: a branch rides its parent's bend |
| F3 | A very long search query wraps inside the one-line field | open, low: the field shows the caret's line; the session search does the same |

Also fixed from the verifiers' notes: the bar's session list button did not focus the search (9708683), the session list had no scroll thumb (26b9cf5), the Commenting on chip was cramped (60877c6), search clear buttons sat further from the edge than the search icon (26b9cf5), and a letter's descender showed under a menu that covered its line (b6566b5).

## Still open

| What | Severity | Why |
|---|---|---|
| sc-10, sc-11, sc-14, sc-17, sc-18 | low | outside the asked scope |
| sc-13, ch-21, and the Hotkeys row tooltip covering the row above | low | a tooltip does not know the card or row it sits over |
| ch-22 | low | the gap is the fallback emoji font's own advance |
| A very long query wraps in the Settings and session search fields | low | the fields have no sideways scroll |
| Single pure black pixels along some strands, seen as holes in captures inside the dark code and task output boxes | low | present before this pass; not visible on a dark panel on screen. Cause not found |
| The Background tasks card always grows to full height | low | listed |
| The Saved settings.json notice sits 6 px under a tall card | low | it is placed between the card and the bar |
| The new-agent drop box sits 8 px from the card's left edge and 6 px from its right and bottom | low | within 1 logical px |
| The step row shows a still orb for agents that are done, waiting or in error | low | as asked: the orb leads the row |
| Strand labels run off the right edge at 1280 after a camera drag | low | labels are not fitted to the window |
| The Side by side chip keeps its name while a narrow pane shows unified | low | noted by the fix agent |
| Git submenu items and Fix CI try to start a real `claude` in demo mode | low | never clicked in tests |
| The Terminal tab shows the shell cursor and the message caret at once | low | |
