import json, os, subprocess, sys, tempfile, threading, time, uuid, queue

work = tempfile.mkdtemp(prefix="nova-spike-")
log_path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(work, "stream.jsonl")
sid = str(uuid.uuid4())
cmd = ["claude", "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose",
       "--session-id", sid, "--model", "haiku", "--permission-mode", "manual", "--permission-prompts", "host"] + sys.argv[2:]
proc = subprocess.Popen(cmd, cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                        text=True, encoding="utf-8", shell=(os.name == "nt"))
lines = queue.Queue()
log = open(log_path, "w", encoding="utf-8")

def pump():
    for line in proc.stdout:
        log.write(line); log.flush()
        try: lines.put(json.loads(line))
        except ValueError: pass
    lines.put(None)

threading.Thread(target=pump, daemon=True).start()
threading.Thread(target=lambda: [sys.stderr.write("ERR " + l) for l in proc.stderr], daemon=True).start()

def send(obj):
    proc.stdin.write(json.dumps(obj) + "\n"); proc.stdin.flush()

def user(text):
    send({"type": "user", "message": {"role": "user", "content": text}})

def control(req):
    rid = str(uuid.uuid4()); send({"type": "control_request", "request_id": rid, "request": req}); return rid

def until_result(answer):
    while True:
        m = lines.get(timeout=240)
        if m is None: return None
        t = m.get("type"); st = m.get("subtype") or (m.get("request") or {}).get("subtype") or ""
        extra = ""
        if t == "assistant": extra = m["message"].get("model", "") + " parent=" + str(m.get("parent_tool_use_id"))
        if t == "user": extra = "parent=" + str(m.get("parent_tool_use_id"))
        print(f"<- {t} {st} {extra}")
        if t == "control_request" and st == "can_use_tool":
            r = m["request"]; print("   permission:", r.get("tool_name"), json.dumps(r.get("input"))[:120])
            send({"type": "control_response", "response": {"subtype": "success", "request_id": m["request_id"],
                  "response": answer(r)}})
        if t == "result": return m

print("session", sid, "cwd", work)
control({"subtype": "initialize"})
user("Use the Write tool to create hello.txt containing 'hi'. Reply with one word.")
until_result(lambda r: {"behavior": "allow", "updatedInput": r["input"]})
user("Now use the Write tool to create nope.txt containing 'x'. Reply with one word.")
until_result(lambda r: {"behavior": "deny", "message": "Denied by the Nova spike."})
control({"subtype": "set_model", "model": "sonnet"})
control({"subtype": "set_permission_mode", "mode": "acceptEdits"})
user("Use the Agent tool once with a general-purpose subagent whose only job is to reply 'pong' without using tools. Then reply with one word.")
until_result(lambda r: {"behavior": "allow", "updatedInput": r["input"]})
proc.stdin.close(); proc.wait(timeout=60)
print("files:", os.listdir(work), "log:", log_path)
