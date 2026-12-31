# Performance results

Performance measures every operation of a program, fixes all the slow parts and
not only the largest, and keeps what it prints the same. On two tools the text
was never tuned on, programs ended up **1.5 and 2 times faster** than the plain
agent made them, with every output unchanged. That is not the 10 times we aimed
for: the plain agent already removes most of the waiting, and what is left is
close to the fastest version we know.

[All specializations](README.md)

## Results

Seconds for a full round of every operation, all versions timed one after the other
on the same quiet PC.

| Task | Slow original | Without | With | Best we know | Gain over without |
|---|---|---|---|---|---|
| **Held out**: photo library server (Node.js) | 9.5 | 0.55 | **0.28** | 0.33 | **2.0x** |
| **Fresh**: ledger command line tool (Node.js) | 17.7 | 1.41 | **0.92** | 1.38 | **1.5x** |
| Tuning: log search tool (Python) | 16.8 | 0.88 | **0.47** | 0.28 | 1.9x |

- Against the slow original that is 34, 19 and 36 times faster with the text, and
  17, 13 and 19 times without it.
- About 0.4 seconds of the ledger row are Node.js itself starting seven times.
- Every output was the same as the original's in every run.

Those are Sonnet 5.6. Opus 5.6 did both unseen tasks once, with the same gain:

| Task | Without | With | Gain over without |
|---|---|---|---|
| **Held out** | 0.61 | **0.31** | **2.0x** |
| **Fresh** | 1.57 | **1.07** | **1.5x** |

## What it costs

| Task | Model | Cost without | Cost with | Time without | Time with |
|---|---|---|---|---|---|
| Held out | Sonnet 5.6 | $0.36 | $0.94 | 7.5 min | 10.4 min |
| Fresh | Sonnet 5.6 | $0.32 | $0.74 | 7.9 min | 8.4 min |
| Tuning | Sonnet 5.6 | $0.39 | $1.29 | 6.7 min | 15.6 min |
| Held out | Opus 5.6 | $1.01 | $2.51 | 9.8 min | 18.2 min |
| Fresh | Opus 5.6 | $0.95 | $2.11 | 4.8 min | 18.7 min |

Use it when speed is the point. For one slow button the plain agent is enough.

## How it was measured

- Each program has several separate causes of slowness and no hint where they are.
  A script the agent never sees runs every operation on generated data and compares
  each output with the original's.
- The fresh task was written after the text was frozen, by an agent that saw
  neither the text nor earlier results.
- The held-out and tuning rows are two runs each way, the fresh row one.

## Limits

- The first timings, taken while other tests ran on the same PC, said 5.4 times for
  the held-out tool. Timed again back to back it is 2.0, and only that is counted.
- The PC was in use while the Opus 5.6 programs were timed. Their numbers are the
  fastest of 5 or 15 alternating rounds for each operation, so compare them only with
  each other. By the middle round the gains are 1.3 and 1.6 times.
- Small programs in Python and JavaScript. A large app with slow parts nobody has looked
  for may gain more or less.
