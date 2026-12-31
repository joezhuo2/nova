# Security review results

Security review follows what an attacker controls through the code, and lists each
hole with how it is used. On real code the text was never tuned on, Sonnet 5.6
found **34 different real problems with it and 9 without it: 3.8 times more**. It
cost 3 times more. On an open source app picked after the text was finished it found
**4.8 times more**: 29 against 6. Opus 5.6 found 5.5 times more there.

[All specializations](README.md)

## Results

| Task | Real problems without | Real problems with | Gain | Medium or worse | False without | False with |
|---|---|---|---|---|---|---|
| **Held out**: parts of a code editor (Rust) | 9 | 34 | **3.8x** | 7.5 → 25 | 0 | 0 |
| **Fresh**: the server of an open source monitoring app (JavaScript) | 6 | 29 | **4.8x** | 4.5 → 16 | 1 | 1 |
| The same, by Opus 5.6 | 6 | 33 | **5.5x** | 5 → 23 | 0 | 2 |
| Tuning: parts of Nova (Rust) | 15 | 35 | 2.3x | 7 → 23 | 1 | 4 |

About a third of what it reports is a hardening tip and not a hole. Those are not
counted above: 19 on the held-out code, against 3.5 without it.

## What it costs

| Task | Cost without | Cost with | Time without | Time with |
|---|---|---|---|---|
| Held out | $2.39 | $7.08 | 4.8 min | 7.1 min |
| Fresh | $1.26 | $3.17 | 5.0 min | 8.7 min |
| Fresh, Opus 5.6 | $2.28 | $9.70 | 3.2 min | 10.7 min |
| Tuning | $2.03 | $4.91 | 4.6 min | 6.8 min |

On large code it starts one subagent per part, which is where the tokens go.

## How it was measured

- Real apps, not planted problems. On small projects of 600 to 1,500 lines with
  20 planted holes the plain agent already found 20 of 20, twice, so those can
  show no gain.
- Every finding was split off and checked against the code by a separate Sonnet
  5.6 agent, which was not told where it came from. It counts only when a concrete
  action triggers it and somebody would notice. Hardening tips, style and theory
  count as nothing, and findings with the same cause count once.
- Reports with more than 72 findings were checked on a random 72 and scaled up.
- Opus 5.6 judged a random 12 of the counted holes again: 10 real, 2 only hardening
  tips, none false.

## Limits

- Sonnet 5.6 where no model is named, and one run per number,
  except two runs for held out without the
  text (11 and 7) and for the fresh app (6 and 6 without, 22 and 36 with).
  Expect the numbers to move from run to run.
- Findings were checked by reading. Nobody reproduced each one in the running
  app.
- Reading the code finds what is there, not everything: a second run finds some
  problems the first one missed.
