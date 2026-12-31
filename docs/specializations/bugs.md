# Bug hunt results

Bug hunt goes through the code function by function and asks what a user can do
to break each one. On a real app the text was never tuned on, Sonnet 5.6 found
**78 different real bugs with it and 8.5 without it: 9.2 times more**. It cost
5.3 times more, so each bug cost less: $0.11 against $0.19. On an open source app
picked after the text was finished it found **3.9 times more**: 119 against 30.5.
Opus 5.6 found 4.6 times more there.

[All specializations](README.md)

## Results

| Task | Real bugs without | Real bugs with | Gain | Medium or worse | False without | False with |
|---|---|---|---|---|---|---|
| **Held out**: parts of a stock ticker (Rust, Svelte) | 8.5 | 78 | **9.2x** | 3 → 26 | 0 | 1.4 |
| **Fresh**: parts of an open source data tool (Python) | 30.5 | 119 | **3.9x** | 13 → 38 | 1 | 1 |
| The same, by Opus 5.6 | 27 | 125 | **4.6x** | 13 → 54 | 1 | 2 |
| Tuning: parts of a code editor (Rust) | 28 | 176 | 6.3x | 12 → 75 | 1 | 4 |

## What it costs

| Task | Cost without | Cost with | Time without | Time with |
|---|---|---|---|---|
| Held out | $1.65 | $8.72 | 4.4 min | 10.3 min |
| Fresh | $1.36 | $6.81 | 4.5 min | 11.8 min |
| Fresh, Opus 5.6 | $4.70 | $15.81 | 6.9 min | 12.9 min |
| Tuning | $2.05 | $6.61 | 5.8 min | 8.4 min |

On large code it starts one subagent per part, which is where the tokens go. Name
the files or folders you care about to keep it small.

## How it was measured

- Real apps, not planted problems. On small projects of 600 to 1,500 lines with
  20 planted bugs the plain agent already found 20 of 20, twice, so those can
  show no gain.
- Every finding was split off and checked against the code by a separate Sonnet
  5.6 agent, which was not told where it came from. It counts only when a concrete
  action triggers it and somebody would notice. Hardening tips, style and theory
  count as nothing, and findings with the same cause count once.
- Reports with more than 72 findings were checked on a random 72 and scaled up.
- Opus 5.6 judged a random 12 of the counted bugs again: 11 real, 1 only a detail,
  none false.

## Limits

- Sonnet 5.6 where no model is named. Opus 5.6 is one run each way. The held-out
  row is the average of two runs each way (10 and
  7 without, 85 and 72 with), and so is the fresh one (30 and 31 without, 113 and
  126 with). The tuning row is one run each way.
- Findings were checked by reading. Nobody reproduced each one in the running
  app.
- Reading the code finds what is there, not everything: a second run finds some
  problems the first one missed.
