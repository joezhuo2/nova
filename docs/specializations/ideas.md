# Ideas only results

Ideas only answers "where should we take this?" from the project's own notes,
numbers and code, and changes nothing. On a project the text was never tuned on,
Sonnet 5.6 missed **none of 24** points a good answer should hold, against 10
without it. Opus 5.6 missed 2.5 against 10.5, **4 times fewer**.

[All specializations](README.md)

## Results

| Task | Model | Missed without | Missed with | Gain |
|---|---|---|---|---|
| **Held out**: a game people stop playing | Sonnet 5.6 | 10.0 of 24 | **0** | nothing left |
| **Held out**: the same | Opus 5.6 | 10.5 of 24 | **2.5** | 4.2x |
| Tuning project | Sonnet 5.6 | 13.0 of 24 | **1.5** | 8.7x |

A third project, the planning tool of a coffee roaster, was written after the text
was frozen and has no checklist. Opus 5.6 read the project and compared the answers
without knowing which was which, each pair in both orders:

| Task | Model | Preferred with | Preferred without | Solid proposals without → with |
|---|---|---|---|---|
| **Fresh**: a roaster's planning tool | Sonnet 5.6 | **4 of 4** | 0 | 9.3 → 10.8 |
| **Fresh**: the same | Opus 5.6 | 2 of 4 | 2 of 4 | 8.8 → 8.8 |

So on Opus 5.6 the gain depends on the project: clear on the game, none on the
roaster.

## What it costs

| Task | Model | Cost without | Cost with | Time without | Time with |
|---|---|---|---|---|---|
| Held out | Sonnet 5.6 | $0.17 | $0.36 | 0.8 min | 4.7 min |
| Held out | Opus 5.6 | $0.40 | $0.64 | 2.2 min | 2.4 min |
| Fresh | Sonnet 5.6 | $0.21 | $0.38 | 1.2 min | 2.2 min |
| Fresh | Opus 5.6 | $0.50 | $0.66 | 1.3 min | 2.4 min |

## How it was measured

- The request is one line, such as "People play a few levels and don't come back,
  and most shared levels are junk. Where should we take the game?"
- The checklist was written before any run, by an agent that did not see the
  text. It holds what the project's notes, data and code show: what was tried
  before, what the numbers say, what a rule forbids, what each option costs.
- Opus 5.5 graded the answers without being told which was which.
- An earlier version of the text named one point that was on both checklists. It
  was taken out and everything here was run again without it.
- Every row is two runs each way. No run changed a file.

## Limits

- Two runs per row. Runs of the same text differ by a point or two.
- One answer with the text made two statements that went against the checklist,
  none without it did.
- A project without notes or numbers has less to find, so expect less there.
