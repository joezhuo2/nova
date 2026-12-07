# Nova UI audit

Date: 2026-12-07. Build: local `main` at 16dd41e, stacked on Release 0.1.8 (issues #27, #41, #42, #61 to #67 included, not yet released).

Method: code-level audit of `src/ui`, `src/main.rs` and `src/platform`. Screenshots came from the `--demo` build with a fake home folder: home, agent card (Messages, Tool calls, Diff), permission card, Settings (General, Hotkeys, Accounts), Claude settings card, slash menu, Session list and Background tasks. Frame bursts covered the panel open animation. A pill morph tried for #67 was later reverted to the original fade and settle at Joe's request.

Nova is a native wgpu app with no web markup, so `impeccable detect` does not apply. The five native dimensions are scored against Windows 11 desktop conventions instead of iOS or Android.

## Audit health score

| # | Dimension | Score | Key finding |
|---|-----------|-------|-------------|
| 1 | Accessibility | 3 | UIA labels everywhere. No visible keyboard focus or Tab traversal for buttons inside a card. |
| 2 | Performance | 3 | Adaptive frame rate. Transcript lookup and accounts folder read run on the UI thread. |
| 3 | Appearance & Theming | 3 | Central colour tokens and high contrast mode. Glass refraction drops contrast over bright strands. |
| 4 | Platform Conformance | 3 | Fluent icons, tray, toasts and Credential Manager. No Snap Layouts on the custom maximise button. |
| 5 | Adaptivity | 3 | Panels clamp to the window, with a 640x420 minimum. The 12-segment bottom bar has no overflow plan. |
| **Total** | | **15/20** | **Good** |

The post-M6 review scored 12/20. Accessibility and conformance went up the most (AccessKit, text scale, reduced motion, tray and single instance).

## Platform conformance verdict

**Pass.** Nova reads as a native Windows app with its own visual world, not a ported website. It has:

- Segoe Fluent Icons glyphs
- tray icon, toasts and taskbar flash
- single instance and a job object
- Credential Manager for API keys and the CredUI prompt
- the native folder picker
- the Windows text scale and high contrast settings

Violations:

- **No Snap Layouts flyout.** The custom maximise button does not answer `WM_NCHITTEST` with `HTMAXBUTTON`, so the Windows 11 flyout never appears.
- **Unowned CredUI dialog.** The API key prompt has no owner window, so it can open behind Nova.
- **Off-system fonts.** Nova uses its own serif and sans fonts instead of Segoe UI Variable. This is a deliberate brand choice and is not counted against the score.

## Executive summary

- Score: **15/20 (Good)**.
- Issues: P0 0, P1 1, P2 7, P3 2.
- Top issues:
  1. Permission card shows the description, not the command, for a high-stakes decision (P1).
  2. Buttons inside a card cannot be reached or seen with the keyboard (P2).
  3. File system work on the UI thread while a card or Settings is open (P2).
  4. Menu item descriptions are hover-only (P2).
  5. No Snap Layouts on the maximise button (P2).
- Next steps: harden the permission card first, then the keyboard focus model, then move the file system work off the UI thread.

## Detailed findings

**[P1] Permission card hides what will run**
- Location: `src/ui/inspect.rs:171` (`permission`), shown in every chat card with a pending request
- Category: Accessibility / Conformance
- Impact: The line reads "Allow Bash Run the test suite?". That is the agent's own description, not `cargo test --workspace`. The user approves a command they cannot see without opening the history. The tool name runs straight into the description, which reads as a typo.
- Recommendation: Put the command (or the file path for Write and Edit) on a mono line under the question, shortened in the middle. Separate the tool from the description, as in "Bash: Run the test suite". The icon-only buttons were a deliberate choice; keep them only if the command is visible.
- Suggested command: /impeccable harden

**[P2] No keyboard focus model inside cards**
- Location: `src/ui/bar.rs` `header_buttons` and the agent header row (export, terminal, Claude settings and pin buttons)
- Category: Accessibility
- Impact: Tab is bound to opening the history, so header buttons can't be reached by tabbing, and no focus ring is ever drawn. Export and Claude settings have no hotkey at all. Screen reader users can still use them through UIA actions. Sighted keyboard users cannot.
- Recommendation: Add a focus ring (frost outline) and a Ctrl+Tab or F6 ring through the header buttons, or give export and Claude settings hotkeys.
- Suggested command: /impeccable harden

**[P2] Menu descriptions only show on hover**
- Location: `src/ui/mod.rs:795` (`Ui::menu`)
- Category: Accessibility
- Impact: The slash menu, the rewind menu and the model lists carry a description after `\t`. It only shows as a tooltip on mouse hover. Moving through the slash menu with the arrow keys shows bare names (`/clear`, `/context` and so on). The UIA label does include the description.
- Recommendation: Draw the description dimmed after the name, or on a second line for the selected row.
- Suggested command: /impeccable clarify

**[P2] File system work on the UI thread**
- Location: `src/ui/bar.rs:1715` (`export::find` every 3 s per open card whose transcript was not found), `src/ui/bar.rs:2354` (`refresh_accounts` every 2 s while Settings is open)
- Category: Performance
- Impact: `find` walks `~/.claude/projects` on the render thread. With hundreds of project folders, or a slow disk, that is a visible hitch every few seconds while a card is open.
- Recommendation: Move both to the background-thread pattern the git refs use, and cache the result per agent.
- Suggested command: /impeccable optimize

**[P2] No Snap Layouts flyout**
- Location: custom caption buttons in `src/main.rs` and `src/platform` (no `HTMAXBUTTON` hit test anywhere in `src`)
- Category: Conformance
- Impact: Windows 11 users expect to hover the maximise button and pick a snap layout. Nova's custom button only toggles maximise.
- Recommendation: Return `HTMAXBUTTON` from `WM_NCHITTEST` over the button rect and draw the hover state from the non-client messages.
- Suggested command: /impeccable adapt

**[P2] Glass contrast over bright strands**
- Location: `src/ui/mod.rs` `GLASS` (alpha 0.5) and the refraction pass, visible in every card screenshot
- Category: Theming
- Impact: Strands behind a card refract into a large red or orange blob behind the text. Body text holds up over the dark scene: DIM is about 6.9:1. It drops when the nucleus or a bright strand sits behind a dense list such as Tool calls or Diff.
- Recommendation: Raise the frost under list areas (the inner `BUBBLE` card), or dim the scene behind the focused card.
- Suggested command: /impeccable polish

**[P2] Bottom bar has no overflow strategy**
- Location: `src/ui/bar.rs` bar layout (menu, 5h, 7d, model week, credits, folder, model, effort, mode, gear, `{}`, activity)
- Category: Adaptivity
- Impact: Twelve segments fit at 1750 px and above. Behaviour at the 640 px minimum width was **not verified** in this pass. The usage readouts are the most likely to collide.
- Recommendation: Collapse the usage readouts into one segment with a hover breakdown below about 1100 px.
- Suggested command: /impeccable adapt

**[P2] Enter can drop the last typed character**
- Location: inline inputs in Settings > Accounts and the Claude settings card (same pattern as the file finder)
- Category: Accessibility / Robustness
- Impact: When Enter arrives in the same frame as the last character, the add uses the text from before that character. Fast typists get a truncated rule or account name.
- Recommendation: Apply pending text input before handling Enter.
- Suggested command: /impeccable harden

**[P3] Session list clips titles without an ellipsis**
- Location: `src/ui/sessions.rs` row titles ("Add keyboard shortcuts to", "Move the settings page to")
- Category: Theming
- Impact: Cut-off titles look like the whole title.
- Recommendation: Elide with "…" as `bar.rs:2016` does.
- Suggested command: /impeccable polish

**[P3] Motion rule in design.md no longer matches the code**
- Location: `docs/design.md` (Scene > Motion: "every spring is critically damped (no overshoot)"), `src/ui/anim.rs` `SPRING`
- Category: Theming / System drift
- Impact: #67 adopted the crystal-design morph spring (cubic-bezier 0.34, 1.56, 0.64, 1). The tab pills overshoot slightly, as the checkbox and switch already did.
- Recommendation: Update design.md's Motion line to name the two curves (EASE for folds, SPRING for pills), or move `Glide` to EASE if overshoot is unwanted.
- Suggested command: /impeccable document

## Patterns and systemic issues

- **Keyboard reach depends on hotkeys.** Every high-value action has a hotkey. Anything without one (export, Claude settings, diff source chips) can only be reached with the mouse or a screen reader. There is no general focus traversal.
- **Hover carries meaning.** Menu descriptions, icon meanings in the card header and the bar segments are only explained in tooltips, which wait 0.45 s.
- **UI-thread file system reads.** Settings, accounts and transcript checks poll the disk from `build`. Git work already runs off-thread, and the same pattern should cover these.

## Positive findings

- Every control registers an AccessKit node with a role, label and state, such as `selected` and `pinned`.
- The Windows text scale, high contrast and Nova's own Reduce motion setting all apply. Reduce motion also turns off the shimmer, stardust and transitions.
- Motion now shares one set of curves: folds, menus and history use the 300 ms EASE; tab pills use the morph spring; panels keep their original fade and settle. All of it stops when motion is reduced.
- Colours are named tokens, most of them in `src/ui/mod.rs`, with no raw colour literals inside the drawing code.
- Segoe Fluent Icons throughout, with a status glyph beside every colour cue, so colour is never the only signal.
- API keys stay in Credential Manager and never touch the config file.

## Recommended actions

1. **[P1] `/impeccable harden`**: show the command in the permission card and fix the "Allow Bash Run…" copy. Make Enter apply pending text first.
2. **[P2] `/impeccable harden`**: focus ring and keyboard traversal for card header buttons, plus hotkeys for export and Claude settings.
3. **[P2] `/impeccable optimize`**: move `export::find` and `refresh_accounts` off the UI thread.
4. **[P2] `/impeccable clarify`**: show menu descriptions inline for the selected row.
5. **[P2] `/impeccable adapt`**: Snap Layouts hit test, and a narrow-window bar layout, checked at 640 px.
6. **[P3] `/impeccable document`**: bring design.md's motion rule in line with the crystal-design curves.
7. **`/impeccable polish`**: ellipsis in the session list, glass frost under lists, then a final pass.

Report only: no fixes were made as part of this audit.
