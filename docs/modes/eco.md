# Eco mode results

Eco mode asks the model to read less, take fewer steps and reply shorter. Your
effort setting stays as it is. Across 63 runs in Eco mode and 63 without it,
it cost **33% less** and finished **42% sooner**, and quality stayed level
(97.3% without, 98.1% with).

[When to use it](../modes.md), and when not to. A later test shows
[which of its rules saves the most](eco-rules.md).

## By model

| Model | Runs (eco + normal) | Quality, normal | Quality, eco | Cost | Tokens | Time |
|---|---|---|---|---|---|---|
| Opus 5.5 | 9 + 9 | 99.5% | 100.0% | -33% | -30% | -47% |
| Sonnet 5.5 | 27 + 27 | 97.2% | 98.1% | -32% | -36% | -50% |
| Haiku 5.5 | 27 + 27 | 95.2% | 96.2% | -35% | -43% | -28% |
| **All** | 63 + 63 | 97.3% | 98.1% | -33% | -36% | -42% |

## By task

| Task | Runs (eco + normal) | Quality, normal | Quality, eco | Cost | Tokens | Time |
|---|---|---|---|---|---|---|
| Build an HTTP API client from a spec | 7 + 7 | 100.0% | 100.0% | -23% | -20% | -30% |
| Find every bug in a job queue, report only | 7 + 7 | 95.2% | 95.8% | -36% | -30% | -43% |
| Write a cron expression parser | 7 + 7 | 100.0% | 100.0% | -31% | -28% | -43% |
| Make an invoicing library match its README | 7 + 7 | 98.5% | 99.2% | -28% | -23% | -41% |
| Plan a risky database migration | 7 + 7 | 90.1% | 94.4% | -51% | -68% | -58% |
| Review a change and report its bugs | 7 + 7 | 97.4% | 99.1% | -26% | -47% | -36% |
| Write a spreadsheet engine | 7 + 7 | 99.7% | 99.7% | -36% | -46% | -35% |
| Make a slow function fast, same results | 7 + 7 | 100.0% | 100.0% | -19% | -30% | -47% |
| Explain a flow through a 50,000-line Rust app | 7 + 7 | 94.4% | 94.4% | -51% | -36% | -42% |

## How it was measured

- Nine tasks: building from a spec, fixing code, making code fast, finding bugs,
  reviewing a change, planning a migration and explaining a large codebase. Each
  run started from a fresh copy of the task's files.
- Every run used Claude Code at high effort, with no plugins or personal
  settings. The only difference was Eco mode's instructions, the text Nova added to
  a new chat up to version 0.6.5. One rule has
  [changed since](eco-rules.md#the-new-eco-text).
- Code was scored by hidden tests the agent never saw. Audits, reviews, plans and
  explanations were scored against a checklist by Opus 5.5, which was not told
  which answer came from which mode.
- Cost is what Claude Code reports at API prices. Each model and task is
  averaged first, then those averages are averaged, so a long task does not count
  more than a short one.

## Limits

- Opus 5.5 ran each task once, and Sonnet 5.5 and Haiku 5.5 three times. Single
  tasks vary from run to run, so trust the totals more than one row.
- The small quality gain is within that variation: read it as "no loss".
- Haiku 5.5 scored slightly lower on the job queue audit and the large codebase.
  No other model and task pair scored lower in Eco mode.
- Written answers had 0.7 false claims each on average, against 0.6 without Eco
  mode.
- Codex, Kiro, opencode and Antigravity were only checked to run in Eco mode, not
  measured.
- These runs worked inside the user's home folder, where Claude Code loads the
  personal `CLAUDE.md` even with user settings off. Runs with and without the
  mode probably both had it.
