# Spike 2: source for the 5h and 7d usage

Result: **yes**, first source in the planned order works.

Every spawned session emits a `rate_limit_event` early in each turn:

```json
{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","rateLimitType":"five_hour","resetsAt":1796571000,
 "unifiedWindows":{"five_hour":{"utilization":0.12,"resetsAt":1796571000,"status":"allowed"},
                   "seven_day":{"utilization":0.4,"resetsAt":1796871600,"status":"allowed"}},
 "isUsingOverage":false,"overageStatus":"allowed"}}
```

`utilization` is 0-1, `resetsAt` is Unix seconds. Both windows come in one event, so the bar needs nothing else.

## Gap and fallback

The event only arrives while a Nova-spawned agent is taking a turn. Until then the bar shows the last cached value (kept in the config file with its timestamp) or `--`. The status line hook and OAuth endpoint were not tried; they stay as fallbacks only if this gap annoys in use.
