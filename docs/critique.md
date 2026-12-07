# Nova design critique

Method: design review only. The detector is not applicable to a native wgpu app.

Date: 2026-12-07. Build: local `main` at 16dd41e. That is Release 0.1.8 plus unreleased work on #27, #41, #42 and #61 to #67.

Surface: the whole app in Operate mode. The review covered:

- the scene and bottom bar
- an agent card with the Messages, Tool calls and Diff tabs
- the permission card
- Settings, the Claude settings card, the slash menu, the Session list and Background tasks

Evidence: screenshots of the `--demo` build with a fake home folder, plus a frame burst of the new panel morph. The review ran in this session, which also built most of these features, so read the scores with that in mind.

## Design health score

| # | Heuristic | Score | Key issue |
|---|-----------|-------|-----------|
| 1 | Visibility of System Status | 3 | Strong live status (pulses, shimmer, beam, CI chip). The permission card hides the command. F1 → 4 |
| 2 | Match System / Real World | 3 | CLI terms carry over well. "Allow Bash Run the test suite?" and the ↥/wrench glyphs read poorly. F1, F5 → 4 |
| 3 | User Control and Freedom | 3 | Esc, Stop, Deny and Rewind all work. Rule removal in Claude settings is instant with no undo. F3 → 4 |
| 4 | Consistency and Standards | 2 | Serif and sans split, the blue tool colour, the bare "Unified" toggle, two removal patterns, motion doc drift. F3, F6, F7, F10, F11 → 3 |
| 5 | Error Prevention | 3 | Two-click account delete. Restore is refused while busy. The Allow press animation guards misclicks. F1, F3 → 4 |
| 6 | Recognition Rather Than Recall | 2 | 7 icon-only header buttons, menu descriptions on hover only, abbreviated bar readouts. F2, F4, F5 → 3 |
| 7 | Flexibility and Efficiency | 4 | Rebindable hotkeys, slash commands, pinned multi-chat panels, rewind and fork, resizable cards. |
| 8 | Aesthetic and Minimalist Design | 3 | The scene is striking and restrained. The bar packs 12 segments and the glass smears strands behind text. F4, F8 → 4 |
| 9 | Error Recovery | 3 | Invalid settings.json shows an error row and is not overwritten. A failed export shows only a cross icon. F12 → 4 |
| 10 | Help and Documentation | 3 | Tooltips name every hotkey, a Hotkeys tab lists them all, prompts carry hint text. The empty scene has no cue, though typing anywhere opens the prompt. F13 → 4 |
| **Total** | | **29/40** | **Good** |

The post-M6 review scored 21/40.

## Design specificity verdict

**LLM assessment.** Nova is authored, not category-interchangeable:

- Agents are strands leaving a nucleus.
- Colour is the model and length is the context used.
- A pulse travels along a strand on every tool call.
- No other Claude client could use this composition unchanged.

The newer surfaces mostly keep that voice:

- Thinking shimmers like the working title.
- Panels now grow out of a pill above the bar, which ties every card to the bar it came from.
- The rewind and copy chips fade in on hover, keeping the history calm.

Where Nova drifts toward generic dark-dashboard UI:

- The Settings and Claude settings cards are plain label-and-value lists.
- The bottom bar is a row of twelve equal-weight readouts.

**Deterministic scan.** Not applicable (native platform).

## Overall impression

The scene carries the product, and the cards have become calm, consistent glass. The new collapse and morph motion makes cards feel like they come from somewhere.

The weak spots are density and hidden meaning:

- The bar and the card headers show everything at once, and explain it only on hover.
- The highest-stakes moment, a permission request, shows the least information.

**Biggest opportunity:** make the permission card the best-designed thing in the app, because it is where users act on trust.

## What's working

1. **Status lives in the scene.** Strand pulse, tip glow, status glyphs, the working beam on cards and the thinking shimmer all share one language. A glance at the nucleus answers "who needs me?" without opening anything.
2. **Keyboard-first power use.** Every common action has a rebindable hotkey shown in its tooltip. Ctrl+1 to 5 switch tabs and Ctrl+4 reaches Accounts. Slash commands and multi-chat pinning make running nine agents workable.
3. **One motion system.** Folds, menus and history height ease over 300 ms. Pills and panels share the morph spring, icons share the draw effect, and Reduce motion turns all of it off.

## Priority issues

**[F1 · P1] The permission card shows the description, not the command**
- Why it matters: "Allow Bash Run the test suite?" is the agent's summary. The command itself (`cargo test --workspace`) is hidden, which is the one moment the user must judge risk. The tool name runs into the description and reads like a typo.
- Fix: Use "Bash: Run the test suite" as the question. Put the command (or file path) on a mono line under it, shortened in the middle. Keep the specular Allow and the hotkey tips.
- Suggested command: /impeccable harden

**[F4 · P2] The bottom bar shows twelve readouts at equal weight**
- Why it matters: The bar holds the menu, 5h usage, 7d usage, model week usage, credits, folder, model, effort, mode, settings, `{}` and activity. That is three times the working memory limit at one glance, and the defaults for new agents (folder, model, effort, mode) are lost among the usage numbers.
- Fix: Merge the four usage readouts into one segment that shows the tightest limit and opens a breakdown on hover. Group gear, `{}` and activity as one icon cluster with a divider.
- Suggested command: /impeccable distill

**[F5 · P2] The card header is seven icon-only buttons**
- Why it matters: The header holds status, fork, CI wrench, `{}`, terminal, pin and chevron. ↥ (fork) and the wrench (CI) are not guessable, and their tooltips wait 0.45 s. Jordan won't find "fix CI"; Alex has to learn each glyph.
- Fix: Keep pin and chevron, and move the rest into a "⋯" menu with labels and hotkeys. Or show the CI state as a text chip in the stats line, where "failing CI" already appears.
- Suggested command: /impeccable clarify

**[F8 · P2] Glass refraction smears strands behind the content**
- Why it matters: Every card shows a large red or orange blur behind its text: the refracted strands and nucleus. It reads as a rendering artifact, not as depth, and lowers contrast in dense lists such as Tool calls and Diff.
- Fix: Increase the frost of the inner list card (`BUBBLE`), or dim the scene behind the focused card. Keep refraction for the rim.
- Suggested command: /impeccable quieter

**[F2 · P2] Menus hide their descriptions until hover**
- Why it matters: The slash menu shows `/clear`, `/context`, `/status` as bare names, although each has a description. Keyboard users never see them. A first-timer can't tell `/clear` (start a new agent here) from a terminal clear.
- Fix: Draw the description dimmed after the name, or under the selected row.
- Suggested command: /impeccable clarify

## Persona red flags

**Alex (power user)**
- Can't Tab to the export, terminal or Claude settings buttons, and export has no hotkey.
- Tooltips wait 0.45 s, so learning the glyph row is slow.
- Arrowing through the slash menu gives no descriptions.

**Sam (accessibility)**
- UIA labels and states are thorough, and text scale, high contrast and Reduce motion are honoured.
- But no focus ring is ever drawn on buttons, and Tab inside a card opens the history instead of moving focus.
- Contrast drops where the nucleus sits behind a list.

**Riley (stress tester)**
- Removing a rule in the Claude settings card writes the file at once, while removing an account needs two clicks.
- Pressing Enter fast after typing can drop the last character of a new rule.
- Sessions from a Claude login account (another `CLAUDE_CONFIG_DIR`) never appear in the scene or Session list, because the watcher only reads `~/.claude`.

**Multi-agent operator (project persona: someone running six to nine agents across folders)**
- The strands make triage fast.
- But approving a permission means trusting a one-line summary.
- The bar's usage numbers compete with the folder, model and mode for the next agent.

## Minor observations

- Session list titles are clipped hard with no ellipsis ("Add keyboard shortcuts to").
- The diff's "Unified / Side by side" toggle is bare text, while "Session edits" next to it is a chip.
- Tool names in the Tool calls tab use the same blue as added lines and "+152".
- The bar and card titles are serif, while the card's stats line and body are sans. Numbers in serif in the bar, next to numbers in sans one card up, read as two systems.
- design.md still says "every spring is critically damped (no overshoot)". The crystal-design morph spring adopted for #67 overshoots slightly on tab pills, as the checkbox and switch already did.
- A rewind fork clears the forked chat's tool calls, diffs and files lists, so the new chat looks emptier than the history it came from.

## Questions to consider

- What if the permission card were the only place that ever used the amber accent, and always showed the exact command?
- Does the bar need usage at all when the nucleus already cools toward red as the 5h limit fills?
- What would the card header look like with two buttons?
- Should glass refract the scene behind text at all, or only at the rim?

## All findings

| ID | P | H | Where | What | Fix |
|----|---|---|-------|------|-----|
| F1 | P1 | 1, 2, 5 | `inspect.rs:171` permission | Shows the description, not the command; "Allow Bash Run…" copy | "Bash: <description>" plus a mono command line |
| F2 | P2 | 6 | `mod.rs:795` menu | Descriptions only as hover tooltips | Draw them dimmed inline for the selected row |
| F3 | P2 | 3, 4, 5 | Claude settings card rule × | Instant delete and save; accounts need two clicks | Same two-click confirm, or an undo notice |
| F4 | P2 | 6, 8 | Bottom bar | 12 equal-weight segments | One usage segment with a breakdown; group the icon buttons |
| F5 | P2 | 2, 6 | Agent card header | 7 icon-only buttons, ambiguous ↥ and wrench | Overflow "⋯" menu with labels; CI as a text chip |
| F6 | P2 | 4 | Bar, titles vs body | Serif and sans split for the same kind of content | Serif for names only; numbers in sans with tabular figures |
| F7 | P2 | 4 | Tool calls tab | Tool names share the "added" blue | Neutral weight or a separate accent |
| F8 | P2 | 8 | All cards | Refraction blob behind text | More frost under lists, or dim the scene behind the focused card |
| F9 | P3 | 4 | `sessions.rs` rows | Titles clipped without "…" | Elide as `bar.rs:2016` does |
| F10 | P3 | 4 | `docs/design.md` Motion | Says no overshoot; SPRING overshoots | Update the doc, or move `Glide` to EASE |
| F11 | P3 | 4 | Diff mode toggle | Bare text next to chips | Chip style |
| F12 | P2 | 9 | Export, Claude login sessions | Failed export shows only a cross; another account's transcripts are invisible | Notice with the reason; watch every configured config dir |
| F13 | P3 | 10 | Empty scene, `main.rs` nucleus | No text on an empty scene and no tooltip on the nucleus; typing anywhere opens the prompt, but nothing says so | One dim line under the nucleus until the first agent: "Type to start an agent" |

Counts: P0 0, P1 1, P2 8, P3 4.

Questions skipped: the brief asked for written reports only, with no fixes and no release, so no follow-up plan was requested.

Report only: no fixes were made as part of this critique.
