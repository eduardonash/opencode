"""Exercise the compiled CLI against a loopback Chat Completions server."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer

requests = []


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        requests.append((self.path, self.headers.get("Authorization"), body))
        msg = {"role": "assistant", "content": "done"}
        if len(requests) == 1:
            msg.update(content=None, tool_calls=[{
                "index": 0, "id": "t1", "type": "function",
                "function": {"name": "write", "arguments": json.dumps(
                    {"path": "test.txt", "content": "example"})}
            }])
        def event(delta, finish):
            chunk = {"id": "test", "object": "chat.completion.chunk", "created": 1,
                     "model": "test", "choices": [{"index": 0, "delta": delta,
                                                   "finish_reason": finish}]}
            return f"data: {json.dumps(chunk)}\n\n"
        reason = "tool_calls" if "tool_calls" in msg else "stop"
        data = (event(msg, None) + event({}, reason) + "data: [DONE]\n\n").encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


exe = Path(__file__).resolve().parent / "target/debug/opencode"
if os.name == "nt":
    exe = exe.with_suffix(".exe")
with HTTPServer(("127.0.0.1", 0), Handler) as server, tempfile.TemporaryDirectory() as cwd:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    env = dict(os.environ, OPENCODE_BASE_URL=f"http://127.0.0.1:{server.server_port}/v1",
               OPENAI_API_KEY="never-forward", OPENCODE_MODEL="test")
    env.pop("OPENCODE_API_KEY", None)
    for args, stdin, expected in [(["run", "hello"], "", 1), ([], "first\nsecond\n/new\nthird\n/exit\n", 3)]:
        result = subprocess.run([exe, *args], cwd=cwd, env=env, text=True, input=stdin,
                                stdout=subprocess.PIPE, timeout=15, check=True)
        assert result.stdout.splitlines() == ["done"] * expected
    server.shutdown()
    assert not (Path(cwd) / "test.txt").exists()
assert len(requests) == 5
assert all(path == "/v1/chat/completions" and auth is None and body["model"] == "test"
           for path, auth, body in requests)
tool = requests[1][2]["messages"][-1]
assert tool["tool_call_id"] == "t1" and "Permission denied" in tool["content"]
assert [m["content"] for m in requests[3][2]["messages"] if m["role"] == "user"] == ["first", "second"]
assert [m["content"] for m in requests[4][2]["messages"] if m["role"] == "user"] == ["third"]
print("CLI smoke tests passed")
