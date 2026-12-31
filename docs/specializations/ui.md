# UI review results

UI review holds what an agent builds to Nova's build standards and has the agent
check it in the running app before it is done. On an app the text was never tuned
on, Sonnet 5.6 left **2.5 faults instead of 7: 2.8 times fewer**. On a fresh small
app it left none instead of 2. **Opus 5.6 gained nothing on the first app** and the same on
the second.

[All specializations](README.md)

## Results

Faults left in the finished app: promised things that fail, plus visible faults such
as uneven gaps or a button that does not react to the pointer.

| App to build | Model | Without | With 0.8.4's text | With the new text | Gain |
|---|---|---|---|---|---|
| **Held out**: parts stock list, 1,500 rows | Sonnet 5.6 | 7.0 | 4.0 | **2.5** | **2.8x** |
| **Fresh**: recipe scaler | Sonnet 5.6 | 2.0 | not run | **0** | none left |
| Tuning: board, timer and session list together | Sonnet 5.6 | 16 | 7 | **2** | 8x |
| **Held out**: the same | Opus 5.6 | 3 | not run | 3 | **none** |
| **Fresh**: the same | Opus 5.6 | 2 | not run | **0** | none left |
| Tuning: the same three | Opus 5.6 | 11 | not run | **3** | 3.7x |

## What it costs

| App | Model | Cost without | Cost with | Time without | Time with |
|---|---|---|---|---|---|
| Held out | Sonnet 5.6 | $0.28 | $0.96 | 1.9 min | 14.4 min |
| Fresh | Sonnet 5.6 | $0.16 | $0.57 | 1.0 min | 8.9 min |
| Tuning, average | Sonnet 5.6 | $0.33 | $0.79 | 2.0 min | 10.8 min |
| Held out | Opus 5.6 | $0.97 | $2.64 | 4.2 min | 27.5 min |
| Fresh | Opus 5.6 | $0.56 | $1.35 | 2.5 min | 11.0 min |
| Tuning, average | Opus 5.6 | $0.98 | $1.93 | 5.0 min | 10.3 min |

It takes much longer because the agent opens the app and tries every view, size and
state. Turn it on for something people will use, not for a quick sketch.

## When you ask it to check

Asked to check an app with 20 planted faults, Sonnet 5.6 found all 20 with and
without the text, so that test can show no gain. With the text it listed 32 more
faults, against 8 without. Nobody checked those.

## How it was measured

- The request says in two or three sentences what to build. It does not mention
  sizes, states, saving or speed.
- A script the agent never sees opens the finished app in a browser and uses it like
  a person: 15 to 20 checks such as input that survives a restart, a clear message
  when data cannot be loaded, a phone-wide window and typing in a search with 1,500
  rows. It then measures gaps, edges, contrast, and how each control reacts.
- The fresh app was written after the text was frozen, by an agent that saw neither
  the text nor earlier results.
- On Sonnet 5.6 held out and fresh are two runs each way, tuning one run per app.

## Limits

- Small web apps in plain HTML, CSS and JavaScript.
- The script counts faults. It does not say which app looks better.
- Opus 5.6 is one run per app. On the held-out app the text did not lower its count:
  it fixed two faults and brought two others, a list and a search that are slow with
  1,500 rows.
