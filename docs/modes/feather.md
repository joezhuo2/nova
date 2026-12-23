# Feather mode results

Feather mode is Eco mode pushed further: the same habits, a lower quality target
and low effort. Across 63 runs in Feather mode and 63 without it, it cost
**57% less** and finished **64% sooner**. Quality was 96.3%, against 97.3%
without it; nearly all of that loss was on Haiku 5.5.

[When to use it](../modes.md), and when not to.

## By model

| Model | Runs (feather + normal) | Quality, normal | Quality, feather | Cost | Tokens | Time |
|---|---|---|---|---|---|---|
| Opus 5.5 | 9 + 9 | 99.5% | 99.4% | -49% | -36% | -64% |
| Sonnet 5.5 | 27 + 27 | 97.2% | 97.9% | -51% | -41% | -64% |
| Haiku 5.5 | 27 + 27 | 95.2% | 91.8% | -69% | -65% | -65% |
| **All** | 63 + 63 | 97.3% | 96.3% | -57% | -47% | -64% |

## By task

| Task | Runs (feather + normal) | Quality, normal | Quality, feather | Cost | Tokens | Time |
|---|---|---|---|---|---|---|
| Build an HTTP API client from a spec | 7 + 7 | 100.0% | 100.0% | -46% | -33% | -50% |
| Find every bug in a job queue, report only | 7 + 7 | 95.2% | 95.8% | -59% | -54% | -71% |
| Write a cron expression parser | 7 + 7 | 100.0% | 100.0% | -52% | -35% | -60% |
| Make an invoicing library match its README | 7 + 7 | 98.5% | 98.5% | -50% | -35% | -63% |
| Plan a risky database migration | 7 + 7 | 90.1% | 88.9% | -82% | -83% | -87% |
| Review a change and report its bugs | 7 + 7 | 97.4% | 96.6% | -48% | -49% | -62% |
| Write a spreadsheet engine | 7 + 7 | 99.7% | 99.3% | -64% | -48% | -61% |
| Make a slow function fast, same results | 7 + 7 | 100.0% | 100.0% | -45% | -35% | -64% |
| Explain a flow through a 50,000-line Rust app | 7 + 7 | 94.4% | 88.1% | -64% | -55% | -60% |

## How it was measured

- Nine tasks: building from a spec, fixing code, making code fast, finding bugs,
  reviewing a change, planning a migration and explaining a large codebase. Each
  run started from a fresh copy of the task's files.
- Every run used Claude Code with no plugins or personal settings. Normal runs
  used high effort; Feather runs used low effort and Feather mode's instructions.
  The first round called it "Eco mode" in those instructions; the rest of the
  text was the same.
- Code was scored by hidden tests the agent never saw. Audits, reviews, plans and
  explanations were scored against a checklist by Opus 5.5, which was not told
  which answer came from which mode.
- Cost is what Claude Code reports at API prices. Each model and task is
  averaged first, then those averages are averaged, so a long task does not count
  more than a short one.

## Limits

- Opus 5.5 ran each task once, and Sonnet 5.5 and Haiku 5.5 three times. Single
  tasks vary from run to run, so trust the totals more than one row.
- Haiku 5.5 lost the most explaining the large codebase (71% against 90%)
  and finding bugs (90% against 97%).
- Opus 5.5 missed one more point on the migration plan (94% against 100%),
  in a single run.
- Written answers had 0.9 false claims each on average, against 0.6 without
  Feather mode.
- Codex was only checked to run in Feather mode, not measured. Other providers
  were not tried.
- These runs worked inside the user's home folder, where Claude Code loads the
  personal `CLAUDE.md` even with user settings off. Runs with and without the
  mode probably both had it.
