# Ideas only results

Ideas only answers "where should we take this?" from the project's own notes,
numbers and code, and changes nothing. On a project the text was never tuned on,
Sonnet 5.6 missed **0.5 of 24** points a good answer should hold, against 10
without it: **20 times fewer**. Opus 5.6 missed 1 against 10.5.

[All specializations](README.md)

## Results

| Task | Model | Runs (without + with) | Missed without | Missed with 0.8.4's text | Missed with the new text | Gain |
|---|---|---|---|---|---|---|
| **Held out**: a game people stop playing | Sonnet 5.6 | 2 + 2 | 10.0 of 24 | 7.0 | 0.5 | **20x** |
| **Held out**: the same | Opus 5.6 | 2 + 2 | 10.5 of 24 | not run | 1.0 | **10.5x** |
| Tuning project | Sonnet 5.6 | 2 + 3 | 13.0 of 24 | 7.5 | 1.3 | 9.8x |

## What it costs

| Model | Cost without | Cost with | Time without | Time with |
|---|---|---|---|---|
| Sonnet 5.6 | $0.17 | $0.43 | 0.8 min | 5.2 min |
| Opus 5.6 | $0.40 | $0.69 | 2.2 min | 3.8 min |

## How it was measured

- The request is one line, such as "People play a few levels and don't come back,
  and most shared levels are junk. Where should we take the game?"
- The checklist was written before any run, by an agent that did not see the
  text. It holds what the project's notes, data and code show: what was tried
  before, what the numbers say, what a rule forbids, what each option costs.
- Opus 5.5 graded the answers without being told which was which.
- No run changed a file, with or without the text.

## Limits

- Two runs per row on the held-out project. One more missed point would turn 20x
  into 10x, so read it as "close to nothing missed".
- The new text made 0.5 false or unwanted points per answer on the held-out
  project, against 0 without it. The text of 0.8.4 made 1.3.
- A project without notes or numbers has less to find, so expect less there.
