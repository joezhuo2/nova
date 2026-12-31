# What the specializations and lessons do, measured

A specialization gives a chat one job, such as Bug hunt or Ship. For 0.8.6 each text
was rewritten and tested against the same agent without it. The aim was 10 times
better in its own field. **Two reach that, and only on some projects.** The others
gain between 1.5 and 9 times, and they all cost more.

| Specialization | What is counted | Without | With | Gain | Cost |
|---|---|---|---|---|---|
| [Bug hunt](bugs.md) | real bugs found | 8.5 | **78** | 9.2x | 5.3x |
| [Review](review.md) | real problems found | 13 | **87** | 6.7x | 5.7x |
| [Security review](security.md) | real holes found | 9 | **34** | 3.8x | 3x |
| [Ideas only](ideas.md) | points missed of 24 | 10 | **0** | none missed | 2.1x |
| [Ship](ship.md) | release checks failed of 30, short request | 20 | **0** | none failed | 2x |
| [UI review](ui.md) | faults left in a new app | 7 | **2.5** | 2.8x | 3.4x |
| [Performance](performance.md) | seconds for every operation | 0.55 | **0.28** | 2x | 2.6x |
| [Lessons](lessons.md) | corrected mistakes repeated | 87% | **14%** | 6x | the same |

These rows are Sonnet 5.6 on projects the texts were never tuned on, except Ship: its
text was changed after an earlier version failed on that project. On open source
apps picked afterwards the three that look for faults gained 3.2 to 4.8 times,
and 2.8 to 5.5 times on Opus 5.6.

## Every project, also those without a gain

| Specialization | Project | Kind | Model | Without | With | Gain |
|---|---|---|---|---|---|---|
| Bug hunt | stock ticker | held out | Sonnet 5.6 | 8.5 | 78 | 9.2x |
| Bug hunt | open source data tool | fresh | Sonnet 5.6 | 30.5 | 119 | 3.9x |
| Bug hunt | code editor | tuning | Sonnet 5.6 | 28 | 176 | 6.3x |
| Review | code editor | held out | Sonnet 5.6 | 13 | 87 | 6.7x |
| Review | open source terminal app | fresh | Sonnet 5.6 | 9.5 | 30 | 3.2x |
| Review | Nova | tuning | Sonnet 5.6 | 9 | 31 | 3.4x |
| Security review | code editor | held out | Sonnet 5.6 | 9 | 34 | 3.8x |
| Security review | open source monitoring app | fresh | Sonnet 5.6 | 6 | 29 | 4.8x |
| Security review | Nova | tuning | Sonnet 5.6 | 15 | 35 | 2.3x |
| Bug hunt | open source data tool | fresh | Opus 5.6 | 27 | 125 | 4.6x |
| Review | open source terminal app | fresh | Opus 5.6 | 13 | 37 | 2.8x |
| Security review | open source monitoring app | fresh | Opus 5.6 | 6 | 33 | 5.5x |
| All three | small projects with 20 planted faults | tuning | Sonnet 5.6 | 20 of 20 | 20 of 20 | **none** |
| Ideas only | a game people stop playing | held out | Sonnet 5.6 | 10 missed | 0 | none missed |
| Ideas only | the same | held out | Opus 5.6 | 10.5 missed | 2.5 | 4.2x |
| Ideas only | roaster's planning tool | fresh | Sonnet 5.6 | preferred 0 of 4 | 4 of 4 | better |
| Ideas only | the same | fresh | Opus 5.6 | preferred 2 of 4 | 2 of 4 | **none** |
| Ideas only | tuning project | tuning | Sonnet 5.6 | 13 missed | 1.5 | 8.7x |
| Ship | second project, short request | seen once | Sonnet 5.6 | 20 failed | 0 | none failed |
| Ship | the same | held out | Opus 5.6 | 15 failed | 0 | none failed |
| Ship | browser extension, short request | fresh | Sonnet 5.6 | 0 failed | 0 | **none** |
| Ship | first project, short request | tuning | Sonnet 5.6 | 11 failed | 0 | none failed |
| Ship | both, full request | both | Sonnet 5.6 | 0 failed | 0 | **none** |
| UI review | parts stock list | held out | Sonnet 5.6 | 7 faults | 2.5 | 2.8x |
| UI review | the same | held out | Opus 5.6 | 3 faults | 3 | **none** |
| UI review | recipe scaler | fresh | Sonnet 5.6 | 2 faults | 0 | none left |
| UI review | the same | fresh | Opus 5.6 | 2 faults | 0 | none left |
| UI review | board, timer and session list | tuning | Sonnet 5.6 | 16 faults | 2 | 8x |
| UI review | the same | tuning | Opus 5.6 | 11 faults | 3 | 3.7x |
| UI review | asked to check 20 planted faults | tuning | Sonnet 5.6 | 20 of 20 | 20 of 20 | **none** |
| Performance | photo library server | held out | Sonnet 5.6 | 0.55 s | 0.28 s | 2.0x |
| Performance | ledger command line tool | fresh | Sonnet 5.6 | 1.41 s | 0.92 s | 1.5x |
| Performance | log search tool | tuning | Sonnet 5.6 | 0.88 s | 0.47 s | 1.9x |
| Performance | photo library server | held out | Opus 5.6 | 0.61 s | 0.31 s | 2.0x |
| Performance | ledger command line tool | fresh | Opus 5.6 | 1.57 s | 1.07 s | 1.5x |
| Lessons | weather station tool | held out | Sonnet 5.6 | 87% repeated | 14% | 6x |
| Lessons | shop back office | tuning | Sonnet 5.6 | 90% repeated | 16% | 5.6x |

## Which one to pick

- **You want everything found**: Bug hunt, Review or Security review, on the files or
  folders you care about. They start one subagent per part of the code.
- **You will say only "wrap it up"**: Ship.
- **You ask an open question about where to go**: Ideas only, on a project that has
  notes and numbers.
- **Other people will use what is built**: UI review.
- **A quick edit or a question**: none. The text does no harm there, but it does not
  help either.

## Do they get in the way?

Every text was also tried on two small requests that have nothing to do with it: a
renamed line and a question. In 28 runs each made the same edit as without a text,
or none for the question, and nothing more.

## How it was measured

- **Real runs.** Claude Code runs in a clean folder, once with the text and once
  without, with the same request, model and effort (high).
- **Three kinds of project.** *Tuning* projects were used while writing. *Held out*
  ones were not. *Seen once* is a project on which an earlier version failed before the
  text was changed. *Fresh* ones and the *open source* apps were picked or written after
  the texts were frozen, and are listed whatever they showed.
- **Findings are checked.** Each one is checked against the code by an agent that is
  not told where it came from, and a sample is checked again by a stronger model.
- **Scripts decide the rest**, the same way for every setup. Only the ideas are graded
  by a model, which does not see which answer is which.

## Limits

- One to three runs per number, so a single number can move by a fifth or more.
- Mostly Sonnet 5.6. Opus 5.6 gains about the same from Bug hunt, Review, Security
  review, Ship and Performance, and less or nothing from UI review and Ideas only.
- The agents ran through Claude Code. Other providers get the same text and were not
  measured.
