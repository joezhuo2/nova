# Which Eco rule saves the most

[Eco mode](eco.md) adds an opening paragraph and seven rules to a chat. Each rule was tested alone against the same tasks with nothing added. **Replying with the result only saved the most, 23%, in a tie with "one edit, one check" at 17%.** No single rule explains Eco: together they saved 41%, with quality within 1 point.

![Bar chart of cost saved: Eco as shipped 41%, all 7 rules 35%, result only 23%, one edit and one check 17%, think briefly 14%, read less 12%, batch calls and trim output 8%, no subagents 0%](eco-rules.svg)

## Each rule alone

Sonnet 5.6 at high effort, 12 tasks, 2 runs per task (1 for "no subagents"). Brackets show the 95% interval. A rule wins if it saves at least 5%, its interval stays above zero, and it loses at most 1 point of quality.

| Added to the chat | Cost saved | Time saved | Quality (98.8% without) | Win |
|---|---|---|---|---|
| Rule 2: think briefly | 14% [6 to 21] | 14% | 0.0 points | Yes |
| Rule 3: read only the lines you need, never reread | 12% [5 to 18] | 15% | -0.2 | Yes |
| Rule 4: batch tool calls, trim output | 8% [-1 to 18] | 14% | -0.4 | Not proven |
| Rule 5: one edit, one check | 17% [7 to 26] | 23% | +0.2 | Yes |
| Rule 6: no subagents | 0% [-8 to 7] | 5% | -0.1 | No |
| Rule 7: reply with the result only | 23% [16 to 29] | 28% | -0.3 | Yes |
| All 7 rules, no opening paragraph | 35% [29 to 41] | 39% | -1.0 | Yes |
| Eco as shipped | 41% [35 to 49] | 48% | -0.5 | Yes |

- **The savings overlap.** The single rules add up to 73%, but all seven together save 35%, since they trim much of the same work.
- **The opening paragraph matters.** It asks for about 80% of the usual quality with as few tokens as possible. With it, the same rules cost another 10% less [6 to 16].
- **Rule 1** (meet every requirement) protects quality, so it was not tested alone.

## What each rule changed

- **Result only:** text between tool calls fell by 77% and the final reply by 30%. The agent also took a quarter fewer turns and thought 22% less. About half of the money saved was output, and the rest was context.
- **One edit, one check:** test and check commands fell from 9.4 to 6.8 per run.
- **Think briefly:** thinking fell by 24%.
- **Read less:** reads fell from 6.2 to 4.3 per run. Rereads were already rare, 0.4 per run without the rule. In the test of reworded rules below it read more often, and still saved 10%.
- **Batch calls, trim output:** tool output fell by only 6%, so it changed little.
- **No subagents:** agents started none on these 12 tasks even without the rule, so it had nothing to change.

Without a mode, cache reads were 12% of the cost, cache writes 44% and output 44%. That is why reading less was not the biggest saving here. Long sessions that keep rereading a large context can look different.

## Reworded rules

Readers suggested three changes. They were tested with a formatter that rewrites files after each edit, and with one check command named in every task. Sonnet 5.6, 12 tasks, 1 run each, with their own baseline.

| Rule | Cost saved | Quality |
|---|---|---|
| Read less, as shipped | 10% [3 to 19] | 0.0 points |
| Read less, but reread if something else changed the file, an edit failed or the context was compacted | 0% [-7 to 7] | -0.7 |
| One edit, one check, as shipped | 12% [4 to 21] | -1.5 |
| One edit, then the one check command given in the task, no others | 20% [14 to 26] | -0.6 |

No edit failed because the formatter had changed the file, so the case the reworded reading rule protects against never came up.

## Subagents on a large job

One request with 26 independent parts, 2 runs per row. Every run scored 99% or more. With so few runs, this shows a direction and nothing more.

| Setup | Subagents started | Cost per run | Time |
|---|---|---|---|
| Nothing added | 8 and 2 | $11.67 and $6.61 | 20 min each |
| No subagents | 0 and 0 | $6.80 and $6.51 | 32 and 31 min |
| Subagents with short briefs | 4 and 26 | $7.51 and $13.44 | 21 and 14 min |

Runs with more subagents cost more, and the one with 26 was the fastest. One agent alone cost the least on average and was the slowest.

## The new Eco text

These results led to a new text for Eco, with one rule changed: "Make each change in one edit, then prove it works with the one check command the task or the project gives you, or one focused check of your own if there is none. Do not invent other checks." Nova uses it from the version after 0.6.5. "Eco as shipped" on this page is the text before that. Feather keeps the old rule, since the new one was not tested there.

| Test, 12 tasks each | Eco as shipped | New text |
|---|---|---|
| Sonnet 5.6, check command given | 37% saved, 98.7% quality | 41% saved, 99.4% quality |
| Sonnet 5.6, no check command | 41% saved, 98.3% quality | 43% saved, 98.2% quality |
| Opus 5.6, check command given | Not run | 39% saved, 99.4% quality |

Compared directly, the new text costs about 5% less than Eco when a check command is given [0.3 to 11], and about the same when there is none [-3 to 7]. A stricter rule about thinking was tried too and did not beat it.

## How it was measured

- The nine tasks of the [first Eco test](eco.md), plus three that split into independent parts: moving 10 modules to a new API, fixing 8 packages and auditing 8 services.
- 342 runs of Claude Code 2.1.354 at high effort, each in a fresh folder with no plugins, personal settings or memory. Setups and tasks were shuffled together.
- Code was scored by hidden tests. Written answers were scored against a checklist by Opus 5.5, which was not told which setup wrote them. 21 answers were graded twice, with the same score each time.
- Savings are averaged per task first, then over tasks. Intervals come from resampling the tasks 10,000 times. The rules for a win were fixed before the first counted run.

## Limits

- The plan was 3 runs per task for each setup. It was cut to 2, and to 1 for "no subagents", because more runs were unlikely to change the ranking.
- The reworded rules and the new text had 1 run per task, so small differences there are uncertain.
- The main test ran 4 at a time. Later runs went up to 9 at a time, so their times are a rough guide.
- No run was long enough to be compacted, so nothing here shows how rule 3 behaves after that.
- Haiku and other providers were not tested. These numbers cannot be compared with the first test, which used older models.
