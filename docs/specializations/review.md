# Review results

Review goes through every change of a branch and lists each real problem, most
important first. On a real branch the text was never tuned on, Sonnet 5.6 found
**87 different real problems with it and 13 without it: 6.7 times more**. It cost
5.7 times more, so each problem cost a little less: $0.09 against $0.10.

[All specializations](README.md)

## Results

| Task | Real problems without | Real problems with | Gain | Medium or worse | False without | False with |
|---|---|---|---|---|---|---|
| **Held out**: two releases of a code editor | 13 | 87 | **6.7x** | 11 → 43 | 0 | 1.4 |
| Tuning: one release of Nova, 7,500 changed lines | 9 | 31 | 3.4x | 3 → 10 | 0 | 0 |

## What it costs

| Task | Cost without | Cost with | Time without | Time with |
|---|---|---|---|---|
| Held out | $1.35 | $7.70 | 3.7 min | 10.4 min |
| Tuning | $2.38 | $5.57 | 6.0 min | 7.7 min |

On a large branch it starts one subagent per part, which is where the tokens go.

## How it was measured

- Real apps, not planted problems. On small projects of 600 to 1,500 lines with
  20 planted bugs the plain agent already found 20 of 20, twice, so those can
  show no gain.
- Every finding was split off and checked against the code by a separate Sonnet
  5.6 agent, which was not told where it came from. It counts only when a concrete
  action triggers it and somebody would notice. Hardening tips, style and theory
  count as nothing, and findings with the same cause count once.
- Reports with more than 72 findings were checked on a random 72 and scaled up.
- Opus 5.6 judged a random 12 of the counted problems again. All 8 from the review
  with the text were real; of the 4 without it, 2 were only details.

## Limits

- Sonnet 5.6 only, and one run per number, except held out without the text: two
  runs, 11 and 15. Expect the numbers to move from run to run.
- Findings were checked by reading. Nobody reproduced each one in the running
  app.
- Reading the code finds what is there, not everything: a second run finds some
  problems the first one missed.
