# Eco mode results

Eco mode asks the model to read less, take fewer steps and reply shorter. Your
effort setting stays as it is. Across 60 runs in Eco mode and 57 without it,
it cost **32% less** and finished **41% sooner**, and quality stayed level
(97.1% without, 98.1% with).

## By model

| Model | Runs (eco + normal) | Quality, normal | Quality, eco | Cost | Tokens | Time |
|---|---|---|---|---|---|---|
| Opus 5.5 | 9 + 9 | 99.5% | 100.0% | -33% | -30% | -47% |
| Sonnet 5.5 | 27 + 27 | 97.2% | 98.1% | -32% | -36% | -50% |
| Haiku 5.5 | 24 + 21 | 94.7% | 96.4% | -31% | -38% | -26% |
| **All** | 60 + 57 | 97.1% | 98.1% | -32% | -35% | -41% |

## By task

| Task | Runs (eco + normal) | Quality, normal | Quality, eco | Cost | Tokens | Time |
|---|---|---|---|---|---|---|
| Build an HTTP API client from a spec | 7 + 6 | 100.0% | 100.0% | -21% | -15% | -28% |
| Find every bug in a job queue, report only | 6 + 5 | 94.7% | 96.3% | -33% | -28% | -40% |
| Write a cron expression parser | 6 + 7 | 100.0% | 100.0% | -31% | -28% | -43% |
| Make an invoicing library match its README | 7 + 6 | 97.7% | 99.2% | -24% | -18% | -37% |
| Plan a risky database migration | 7 + 7 | 90.1% | 94.4% | -51% | -68% | -58% |
| Review a change and report its bugs | 7 + 7 | 97.4% | 99.1% | -26% | -47% | -36% |
| Write a spreadsheet engine | 7 + 6 | 99.7% | 99.7% | -34% | -45% | -36% |
| Make a slow function fast, same results | 6 + 6 | 100.0% | 100.0% | -18% | -27% | -46% |
| Explain a flow through a 50,000-line Rust app | 7 + 7 | 94.4% | 94.4% | -51% | -36% | -42% |

## How it was measured

- Nine tasks: building from a spec, fixing code, making code fast, finding bugs,
  reviewing a change, planning a migration and explaining a large codebase. Each
  run started from a fresh copy of the task's files.
- Every run used Claude Code at high effort, with no plugins or personal
  settings. The only difference was Eco mode's instructions, the same text Nova
  adds to a new chat.
- Code was scored by hidden tests the agent never saw. Audits, reviews, plans and
  explanations were scored against a checklist by Opus 5.5, which was not told
  which answer came from Eco mode.
- Cost is what Claude Code reports at API prices. Each model and task is
  averaged first, then those averages are averaged, so a long task does not count
  more than a short one.

## Limits

- Opus 5.5 ran each task once; Sonnet 5.5 and Haiku 5.5 ran each one to
  three times. Single tasks vary from run to run, so trust the totals more than
  one row.
- The small quality gain is within that variation: read it as "no loss".
- Haiku 5.5 lost a little on the large codebase (88% against 90%). No other model
  and task pair scored lower in Eco mode.
- Written answers had 0.7 false claims each on average, against 0.5 without Eco
  mode.
- Codex, Kiro, opencode and Antigravity were only checked to run in Eco mode, not
  measured.
