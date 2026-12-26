"""Shared stdio client and real desktop fixtures. Use an idle, dedicated desktop."""
import json
import os
import queue
import re
import secrets
import subprocess
import sys
import tempfile
import threading
import time
from contextlib import contextmanager
from pathlib import Path


@contextmanager
def child(command, **kwargs):
    with subprocess.Popen(command, **kwargs) as process:
        try:
            yield process
        finally:
            process.kill()
            process.wait()


@contextmanager
def fixture():
    with tempfile.TemporaryDirectory() as directory:
        state = Path(directory) / "state"
        title = "Fixture" + secrets.token_hex(6)
        if sys.platform == "win32":
            command = ["powershell.exe", "-NoProfile", "-STA", "-File",
                       Path(__file__).with_name("window.ps1")]
        else:
            command = [sys.executable, Path(__file__).with_name("gtk.py")]
        with child([*command, state, title]) as process:
            check_state(state, "0:", process)
            yield title, state


def check_state(path, expected, process=None):
    for _ in range(200):
        if process and process.poll() is not None:
            raise RuntimeError("fixture exited during startup")
        try:
            if path.read_text(encoding="utf-8") == expected:
                return
        except OSError:
            pass
        time.sleep(0.05)
    raise RuntimeError("fixture state mismatch")


class Server:
    def __init__(self, process):
        self.pid = process.pid
        self.input = process.stdin
        self.responses = queue.Queue()
        self.id = 0
        threading.Thread(target=self.read, args=(process.stdout,), daemon=True).start()
        self.send("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                 "clientInfo": {"name": "fixture", "version": "1"}})
        self.receive()
        self.send("notifications/initialized", {})

    def read(self, output):
        for line in output:
            self.responses.put(line)
        self.responses.put(None)

    def send(self, method, params):
        msg = {"jsonrpc": "2.0", "method": method, "params": params}
        if not method.startswith("notifications/"):
            self.id += 1
            msg["id"] = self.id
        print(json.dumps(msg), file=self.input, flush=True)

    def receive(self):
        try:
            line = self.responses.get(timeout=50)
        except queue.Empty:
            raise RuntimeError("MCP timeout") from None
        if not line:
            raise RuntimeError("MCP server exited")
        reply = json.loads(line)
        if reply.get("id") != self.id or "result" not in reply:
            raise RuntimeError("unexpected MCP response")
        return reply["result"]

    def call(self, name, **arguments):
        self.send("tools/call", {"name": name, "arguments": arguments})
        result = self.receive()
        if result["isError"]:
            raise RuntimeError(f"{name} failed")
        return result["structuredContent"]

    def attach(self, app, title, hosted=False):
        for _ in range(60):
            self.send("tools/call", {"name": "observe", "arguments": {"app": app}})
            if hosted:
                from review import consent
                hosted = not consent(self.pid, self.responses)
            result = self.receive()
            if result["isError"] and "not open" not in result["structuredContent"].get("error", ""):
                raise RuntimeError("observe failed, check app consent and accessibility")
            view = result["structuredContent"]
            if not result["isError"] and title in view["app"] and view["untrusted_elements"]:
                return view
            time.sleep(0.1)
        raise RuntimeError("fixture unavailable, check desktop accessibility")


@contextmanager
def server(binary):
    with tempfile.TemporaryDirectory() as home:
        env = dict(os.environ, OPENFALL_HOME=home, OPENFALL_OVERLAY="0")
        with child([binary, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                   text=True, encoding="utf-8", env=env) as process:
            yield Server(process)


def control(view, pattern):
    ids = [int(match[1]) for row in view["untrusted_elements"]
           if (match := re.fullmatch(r"#(\d+) " + pattern, row))]
    if len(ids) != 1:
        raise RuntimeError("expected one matching fixture control")
    return ids[0]


def exercise(binary):
    with fixture() as (title, state), server(binary) as client:
        hosted = os.getenv("GITHUB_ACTIONS") == "true" and os.getenv("OPENFALL_FIXTURE_CI") == "1"
        view = client.attach(title, title, hosted)
        field = control(view, r".*\(editable.*")
        client.call("act", steps=[{"op": "type", "id": field, "text": "violet"}])
        check_state(state, "0:violet")
        button = control(client.call("observe"), 'button "Count".*')
        client.call("act", steps=[{"op": "click", "id": button, "expect": "Count 1"}])
        check_state(state, "1:violet")
        button = control(client.call("observe"), 'button "Count 1".*')
        steps = [{"op": "wait", "text": "never visible", "timeout": 10},
                 {"op": "click", "id": button}]
        client.send("tools/call", {"name": "act", "arguments": {"steps": steps}})
        time.sleep(0.25)
        client.send("notifications/cancelled", {"requestId": client.id})
        reply = client.receive()
        results = reply["structuredContent"].get("results", [])
        if (not reply["isError"] or len(results) != 2 or "Cancelled" not in results[0].get("error", "")
                or results[1].get("skipped") != 1):
            raise RuntimeError("wait was not cancelled")
        client.call("observe")
        check_state(state, "1:violet")


if __name__ == "__main__":
    exercise(sys.argv[1])
