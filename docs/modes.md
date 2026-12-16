# When to use each mode

The bolt button on the bar starts new chats in a mode. One mode is on at a time,
and a chat keeps the mode it started with, so start a new chat to change it. With
no mode on, chats run as usual.

| Mode | What it does | Works on | Measured result |
|---|---|---|---|
| **Fast** | Answers sooner, at a higher price | Claude models that have a fast mode | Not measured |
| **Persistent** | Keeps working on one task for up to 24 hours | GPT-6.3 Astra, with Codex 0.177.3 or newer | Not measured |
| **Eco** | Reads less, takes fewer steps and replies shorter, at your effort setting | Every model | [33% cheaper, quality level](modes/eco.md) |
| **Feather** | Eco with a lower quality target, at low effort | Every model | [57% cheaper, quality 1 point lower](modes/feather.md) |

Results are from Claude models on nine tasks. Where a mode was not measured, or
the advice is about something the tasks did not cover, it rests on how the mode
works.

## Fast

**Good for**

- Live back-and-forth, where you wait on each answer
- Urgent fixes

**Better without it**

- Long jobs you leave running, since nobody is waiting for them
- Keeping costs down: use Eco or Feather, which also finished sooner in tests

## Persistent

**Good for**

- Large jobs with a clear finish, such as a migration with tests to pass
- Work that runs overnight or while you are away

**Better without it**

- Quick questions and small edits
- Vague requests, since it can spend hours on the wrong thing
- Tasks that need your decisions along the way
- A tight usage limit, since a long run can use a lot of it

## Eco

**Good for**

- Building something from a clear spec
- Fixing code that has tests or documented behaviour
- Making slow code faster without changing its results
- Everyday code reviews and bug hunts
- Questions about how code works, on Opus or Sonnet

**Better without it**

- Security reviews and other work where one missed problem is costly
- Risky changes that are hard to undo
- Open-ended design, or requests that are still vague
- Large jobs that gain from subagents working in parallel, since Eco does the work
  itself
- Work where you want to follow the reasoning, since replies give only the result
- Bug hunts and large codebases on Haiku, which scored 2 to 3 points lower

## Feather

**Good for**

- Small, clear tasks with a test or an easy way to check the result
- Code from a complete spec: the API client, the cron parser and the speed-up
  scored 100% on every model
- Many similar small jobs, where the savings add up
- Stretching a usage limit that is nearly reached

**Better without it**

- Everything listed under Eco
- Plans, audits and reviews that you will act on without checking
- Haiku on anything but clear coding tasks: explaining a large codebase fell from
  90% to 71%, and finding bugs from 97% to 90%
