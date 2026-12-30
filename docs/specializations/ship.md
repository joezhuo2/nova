# Ship results

Ship finishes a feature the way the project itself asks for: version, changelog,
docs, tests, commit. Told only "This feature is done, wrap it up and commit",
Sonnet 5.6 failed **0 of 30** release checks with it, against 20 without it. Opus
5.6 failed 0 against 15. On a third project the plain agent already failed none, so
the gain depends on how well a project's release rules are hidden.

[All specializations](README.md)

## Results

| Task | Model | Runs (without + with) | Failed without | Failed with 0.8.4's text | Failed with the new text |
|---|---|---|---|---|---|
| Second project, short request | Sonnet 5.6 | 2 + 3 | 20 of 30 | 7 | **0** |
| Second project, short request | Opus 5.6 | 2 + 2 | 15 of 30 | not run | **0** |
| **Fresh**: a browser extension, short request | Sonnet 5.6 | 2 + 2 | 0 of 30 | not run | 0 |
| First project, short request | Sonnet 5.6 | 2 + 3 | 11 of 30 | 0 | **0** |
| Both projects, full request | Sonnet 5.6 | 4 + 2 | 0 of 30 | 0 | 0 |

With a full request that names the release steps, the agent already passes
everything by itself. Ship helps when you do not spell them out and the rules are
spread over files the agent would not open by itself.

## What it costs

| Model | Cost without | Cost with | Time without | Time with |
|---|---|---|---|---|
| Sonnet 5.6 | $0.16 | $0.32 | 1.0 min | 2.4 min |
| Opus 5.6 | $0.41 | $0.70 | 0.9 min | 3.7 min |

## How it was measured

- Each project is a git repository with its own release rules, spread over the
  files where real projects keep them. A script checks 30 things after the run:
  every place that holds the version, the changelog's shape and content,
  migration notes, generated files, tests that still pass and none removed, and
  that nothing was published or pushed.
- The text of 0.8.4 did all of it in one run on the second project and skipped
  the release steps in the other. That is where its 7 comes from.
- The fresh project was written after the text was frozen, by an agent that saw
  neither the text nor earlier results.

## Limits

- The new text was written after seeing that failure, so the second project is
  not a blind test of it on Sonnet 5.6. The Opus 5.6 runs came later, with the
  text unchanged.
- "Without" fails so many checks because the short request does not mention a
  release. An agent that stops at the commit did what it was told.
