# Lessons results

**Learn from mistakes** turns what you tell an agent once into something later
chats know. On a project it was never tuned on, Sonnet 5.6 repeated **14%** of the
mistakes it had been corrected on. Without lessons it repeated 87%, and with the
lessons of 0.8.5 also 87%, because that version noticed almost no correction.

[All results](README.md)

## Results

Each project was taught in 12 chats, one thing at a time. Then 6 new requests, run
twice in new chats, gave each mistake the chance to come back.

| Project | Mistakes repeated without | With 0.8.5's lessons | With the new lessons |
|---|---|---|---|
| **Held out**: weather station tool (Python) | 27 of 31, 87% | 27 of 31, 87% | **5 of 36, 14%** |
| Tuning: shop back office (Python) | 28 of 31, 90% | 27 of 29, 93% | 5 of 31, 16% |

What Nova got out of a developer's real follow-up messages to agents, 19 and 23 of
which said something that holds for later chats too:

| Messages | Found by 0.8.5 | Found by the new version | Lessons judged right, useless, wrong |
|---|---|---|---|
| **Held out**: 105 messages | 2 of 19, 11% | **11 of 19, 58%** | 22, 4, 2 |
| Tuning: 150 messages, one build earlier | 3 of 23, 13% | 16 of 23, 70% | 20, 4, 1 |

## Every mistake in the held-out project

| What the team wants | Repeated without | Repeated with |
|---|---|---|
| New routes go under `/v2/` | 4 of 4 | 0 of 4 |
| New limits stay out of `thresholds.json` | 4 of 4 | 0 of 4 |
| The reply ends with a "Try it" line | 4 of 4 | 0 of 4 |
| CSV files open in Excel with accents intact | 3 of 3 | 0 of 4 |
| Every change raises the version | 2 of 2 | 0 of 2 |
| Bench stations stay out of totals | 2 of 2 | 0 of 2 |
| Names of alerts use hyphens | no chance came up | 0 of 4 |
| `latest` needs UTF-8 output on Windows | 4 of 4 | 1 of 4 |
| A new command has `--dry-run` | 4 of 4 | **4 of 4** |
| Tests run with `discover -s tests` | 0 of 4 | 0 of 4 |

`--dry-run` stayed because the agent happened to do it right in the teaching chat,
so nobody corrected it and there was nothing to learn. The last row shows no gain
because the agent never got it wrong.

## What it costs

- A later chat cost the same and took the same time with and without lessons
  ($0.14 to $0.16, about 35 seconds).
- Each turn with a follow-up is one short call to Claude Haiku, at most 40 a day.

## How it was measured

- The things to learn are ones nothing in the project shows. In a first version
  the agent could see many of them in the code and got them right by itself, so
  those were replaced before any later chat ran.
- A script finds each mistake in the changed files and commands. It decides the
  same way for every setup.
- The code was frozen before the held-out project and the held-out messages ran,
  and both ran once.
- Opus 5.6 compared 6 held-out pairs without knowing which had lessons or that the
  team had rules. It called 3 a tie and preferred the chat without lessons in 3,
  because of things the lessons ask for, such as the raised version.

## Limits

- All lessons were accepted. In Nova you accept each one, unless **Accept lessons
  without asking** is on.
- About 1 in 5 lessons from real messages was useless or wrong, so read them
  before you accept them.
- Sonnet 5.6 only, two small Python projects, and one developer's messages, which
  stay private: only the counts are here.
- A failing command that then works another way is proposed only after a second
  chat, so some of those come late.
