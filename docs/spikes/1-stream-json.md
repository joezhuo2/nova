# Spike 1: driving `claude -p` over stream-json

Result: **yes**. Tested with CLI 2.1.337 by `spikes/stream_json.py`.

## Launch

```
claude -p --input-format stream-json --output-format stream-json --verbose
       --session-id <uuid> --model <m> --permission-mode manual
       --permission-prompts host --permission-prompt-tool stdio
```

`--permission-prompts host` alone is not enough: without `--permission-prompt-tool stdio` every prompt is denied at once and only a `system/permission_denied` line appears.

## Stdin messages

| Purpose | Line |
|---|---|
| Handshake (returns slash commands, skills, models) | `{"type":"control_request","request_id":"<id>","request":{"subtype":"initialize"}}` |
| Prompt or follow-up | `{"type":"user","message":{"role":"user","content":"<text>"}}` |
| Change model | `request: {"subtype":"set_model","model":"sonnet"}` → response `{"model":"claude-sonnet-5-5"}` |
| Change mode | `request: {"subtype":"set_permission_mode","mode":"acceptEdits"}` → also emits `system/status` with `permissionMode` |
| Change effort | `set_effort` is unsupported. `request: {"subtype":"apply_flag_settings","settings":{"effortLevel":"low"}}` is accepted; whether it takes effect is unverified. Fallback: restart with `--resume <id> --effort <e>`. |

Follow-ups on the same stdin continue the same session; each turn ends with a `result` line.

## Permission round trip

Request on stdout:

```json
{"type":"control_request","request_id":"…","request":{"subtype":"can_use_tool","tool_name":"Write","display_name":"Write",
 "input":{"file_path":"…\\hello.txt","content":"hi"},"description":"hello.txt",
 "permission_suggestions":[{"type":"setMode","mode":"acceptEdits","destination":"session"}],"tool_use_id":"toolu_…"}}
```

Answer on stdin:

```json
{"type":"control_response","response":{"subtype":"success","request_id":"…","response":{"behavior":"allow","updatedInput":{…the input…}}}}
{"type":"control_response","response":{"subtype":"success","request_id":"…","response":{"behavior":"deny","message":"…"}}}
```

Allow wrote the file; deny returned the message to the model as an `is_error` tool result.

## Subagents

- Parent `assistant` line carries the `Agent` tool use: `input.description`, `input.subagent_type`, optional `input.model`.
- `system/task_started`: `task_id`, `tool_use_id`, `description`, `subagent_type`, `spawn_depth`.
- Subagent `assistant` and `user` lines carry `parent_tool_use_id` = the Agent tool use id.
- `system/task_updated` (`patch.status`) and `system/task_notification` (`status`, `summary`, `usage.total_tokens`, `usage.tool_uses`, `usage.duration_ms`) close it.

## Other lines worth mapping

`system/init` (model, tools, cwd, session id; re-sent each turn), `rate_limit_event` (see spike 2), `system/thinking_tokens`, `system/post_turn_summary`, `system/notification`, `system/hook_started|hook_response` (ignore), `result` (`usage`, `total_cost_usd`, `duration_api_ms`, `stop_reason`).
