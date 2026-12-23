# When to use each mode

A mode changes how a new agent works: sooner, longer or cheaper. Click the
mode button on the bar (a bolt until you use a mode) and pick one. Rest the pointer
on an icon for its name and what it does. A rule in More > Manage > Workflows can pick a mode
for the chats it starts, and a coordinator can pick one for each chat it starts.

| Mode | What it does | Works on | Measured result |
|---|---|---|---|
| **Fast** | Answers sooner, at a higher price | Claude and Codex models that have a fast mode | Not measured |
| **Persistent** | Keeps working on one task for up to 24 hours | GPT-6.3 Astra, with Codex 0.177.3 or newer | Not measured |
| **Eco** | Reads less, takes fewer steps and replies shorter, at your effort setting | Every model | [33% cheaper, quality level](modes/eco.md) |
| **Feather** | Eco with a lower quality target, at low effort | Every model | [57% cheaper, quality 1 point lower](modes/feather.md) |
| **Ultracode** | Splits a large task across many agents in parallel and checks their results before merging | Every model | Not measured |

> [!IMPORTANT]
> One mode is on at a time, and it applies to **new** chats only. A chat keeps the
> mode it started with, so start a new chat to change it; only Ultracode can be
> turned off in a running chat. With no mode on, chats run as usual.

## Which one to pick

| Your situation | Pick |
|---|---|
| Everyday work, and you want to spend less | **Eco** |
| A small, clear task that is easy to check | **Feather** |
| Your usage limit is nearly reached | **Feather**, or **Eco** if the task is hard |
| You are waiting on every answer and the price does not matter | **Fast** |
| A large job to leave running, with a clear finish | **Persistent** |
| An audit, a migration across many files, a big refactor, research or a review | **Ultracode** |
| A security review, a risky change or a vague request | No mode |

> [!TIP]
> Not sure? Start with Eco. In tests it cost a third less and finished sooner, and
> quality did not drop.

## How Eco and Feather compare

Both were tested on nine coding tasks against the same tasks with no mode on, 63
runs each way per mode.

| | No mode | Eco | Feather |
|---|---|---|---|
| Quality, all models | 97.3% | 98.1% | 96.3% |
| Quality, Opus 5.5 | 99.5% | 100.0% | 99.4% |
| Quality, Sonnet 5.5 | 97.2% | 98.1% | 97.9% |
| Quality, Haiku 5.5 | 95.2% | 96.2% | 91.8% |
| Cost | | 33% less | 57% less |
| Time | | 42% less | 64% less |
| False claims per written answer | 0.6 | 0.7 | 0.9 |

> [!NOTE]
> Eco's higher score is within the normal variation between runs, so read it as
> "no loss", not as "better". Opus ran each task only once. All results are from
> Claude models; on other providers, Eco and Feather give the same instructions
> but their savings are not measured.

Where a mode was not measured, or the advice below is about something the tasks
did not cover, it rests on how the mode works.

## Ultracode

For very large or complex tasks. The chat plans the work in parts, starts one
agent per part in parallel, has separate agents check each result, and combines
the checked results. Quality and coverage come first.

> [!WARNING]
> Ultracode uses many agents and far more tokens than a normal chat. It works
> best in a project's coordinator (`Alt+L`), which can run the work as threads
> you can review.

- **Claude models** use Claude Code's own ultracode (dynamic workflows): Nova
  turns it on for the whole session.
- **Other providers** are run by Nova: the chat gets Nova's chat tools and
  shared memory, starts `Fan out:` and `Verify:` chats and merges their results.
- The chat's **Workflow** view shows the phases and each agent's state, and the
  agents branch off the chat's strand.
- **Run size** in Settings > New agents caps the agents one run uses at once
  (default 10). **Auto ultracode** (off by default) starts large-looking tasks
  in ultracode and says so.
- With the chat's card open, click the Ultracode icon in the mode menu to turn
  it off for that chat.

## Fast

Turns on the provider's own fast mode: the same model answers sooner, and each
token costs more. Nova adds no instructions, and your effort setting stays.

> [!WARNING]
> Fast mode costs more than a normal chat. On Claude it is paid from usage
> credits, not from your plan's included usage.

**Good for**

- Live back-and-forth, where you wait on each answer
- Urgent fixes, such as a broken release
- Short sessions, where the higher price stays small

**Better without it**

- Long jobs you leave running, since nobody is waiting for them
- Keeping costs down: use Eco or Feather, which also finished sooner in tests

> [!NOTE]
> On a model with no fast mode, the chat runs as usual.

## Persistent

Uses Codex's own persistent level: the agent keeps working on one task, for up to
24 hours, instead of stopping early to report back.

> [!IMPORTANT]
> Only GPT-6.3 Astra offers it, and only with Codex 0.177.3 or newer. On any other
> model the chat runs as usual.

**Good for**

- Large jobs with a clear finish, such as a migration with tests to pass
- Work that runs overnight or while you are away
- Long lists of similar fixes, where an agent often stops halfway

**Better without it**

- Quick questions and small edits
- Vague requests, since it can spend hours on the wrong thing
- Tasks that need your decisions along the way

> [!TIP]
> Say what "done" means in your first message: the tests that must pass, the files
> that must change and what to leave alone.

> [!CAUTION]
> A long run can use up a large part of your usage limit, and it can change many
> files while you are away. Start it in its own git worktree (Settings > New
> agents), and give it only the permissions the job needs.

## Eco

Tells the agent to save on how it works, not on what you asked for:

- It searches for the lines it needs instead of reading whole files.
- It groups tool calls and keeps command output short.
- It proves a change with the one check command your task or project names, or
  one focused check of its own, and does not invent others.
- It does the work itself instead of starting subagents.
- It replies with the result only, in a few sentences.

Your effort setting stays as it is.

**Good for**

- Building something from a clear spec
- Fixing code that has tests or documented behaviour
- Making slow code faster without changing its results
- Everyday code reviews and bug hunts
- Questions about how code works, on Opus or Sonnet

**Better without it**

- Open-ended design, or requests that are still vague
- Large jobs that gain from subagents working in parallel
- Work where you want to follow the reasoning, since replies give only the result
- Bug hunts and large codebases on Haiku, which scored 2 to 3 points lower

> [!WARNING]
> Use no mode for security reviews, and for changes that are hard to undo. Eco
> checks its work less, and there one missed problem can cost more than the mode
> saves.

[How Eco was measured](modes/eco.md), and [what each of its rules saves](modes/eco-rules.md)

## Feather

Eco's instructions with a lower quality target, at low effort whatever your effort
setting says. It is the cheapest mode and the quickest in tests.

**Good for**

- Small, clear tasks with a test or an easy way to check the result
- Code from a complete spec: the API client, the cron parser and the speed-up
  scored 100% on every model
- Many similar small jobs, where the savings add up
- Stretching a usage limit that is nearly reached

**Better without it**

- Everything listed under Eco
- Plans, audits and reviews that you will act on without checking

> [!WARNING]
> Avoid Feather on Haiku for anything but clear coding tasks. Explaining a large
> codebase fell from 90% to 71%, and finding bugs from 97% to 90%.

> [!TIP]
> If a Feather chat misses something, start a new chat in Eco or with no mode
> for that part, since a chat keeps its mode.

[How Feather was measured](modes/feather.md)
