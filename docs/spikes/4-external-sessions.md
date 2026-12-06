# Spike 4: running versus idle for external sessions

Result: **yes**, and better than planned: Claude Code keeps a live-session registry.

## Registry (primary)

`~/.claude/sessions/<pid>.json`, one per running interactive session:

`pid`, `sessionId`, `cwd`, `name`, `status` (`busy` while working), `statusUpdatedAt`, `startedAt`, `kind`, `entrypoint`, `version`.

- Session alive: the file exists and the pid is a running process (stale files from crashes need the pid check).
- Working: `status == "busy"`; idle otherwise.
- `name` gives a ready-made strand title.
- The `<pid>.<hash>.key` files next to it are secrets; Nova never reads them.

## Transcript tail (fallback, and for headless sessions)

Looking only at `assistant`, `user` and `system` lines in `<session>.jsonl` (many other line types such as `attachment`, `api-request`, `custom-title` are noise):

| Last such line | State |
|---|---|
| `system` / `stop_hook_summary`, or `assistant` with `stop_reason: end_turn` | idle |
| `assistant` with `stop_reason: tool_use`, or `user` (prompt or tool result) | working |

Checked on six sessions on this machine, including this one while running. Combine with file age: a working tail that has not been written for several minutes is shown as stalled, not working.
