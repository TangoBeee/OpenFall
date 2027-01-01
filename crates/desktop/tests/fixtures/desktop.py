"""Shared stdio client and real desktop fixtures. Use an idle, dedicated desktop."""
from collections import deque
import json
import os
import queue
import re
import secrets
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from functools import partial
from contextlib import contextmanager
from pathlib import Path


@contextmanager
def child(command, **kwargs):
    if sys.platform == "win32":
        kwargs["creationflags"] = subprocess.CREATE_NO_WINDOW
    with subprocess.Popen(command, **kwargs) as process:
        try:
            yield process
        finally:
            process.kill()
            process.wait()


@contextmanager
def fixture():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as directory:
        state = Path(directory) / "state"
        # Letters only: many digits in a row are hidden like a phone number.
        title = "Fixture" + letters(12)
        if sys.platform == "win32":
            # Under its own name the window would be a terminal, where Ctrl+C stops what runs.
            program = Path(directory) / f"{title}.exe"
            shutil.copy(Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe", program)
            command = [program, "-NoProfile", "-STA", "-File",
                       Path(__file__).with_name("window.ps1")]
        else:
            command = [sys.executable, Path(__file__).with_name("gtk.py")]
        with child([*command, state, title]) as process:
            check_state(state, "0:", process)
            yield title, state, process


def check_state(path, expected, process=None):
    for _ in range(200):
        if process and process.poll() is not None:
            raise RuntimeError("fixture exited during startup")
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
            if f"{data['count']}:{data['text']}" == expected:
                return
        except (OSError, ValueError):
            pass
        time.sleep(0.05)
    raise RuntimeError("fixture state mismatch")


def letters(count):
    return "".join(secrets.choice("bcdfghjkmnpqrstvwxz") for _ in range(count))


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
        raise RuntimeError(f"fixture unavailable, check desktop accessibility\nlast answer: {json.dumps(result)[:1500]}\n{known(title)}")


def known(title):
    """Whether the window is there at all, and whether the system tells other programs about it."""
    if sys.platform == "win32":
        import ctypes
        return f"window: {ctypes.windll.user32.FindWindowW(None, title)}"
    see = ("import gi; gi.require_version('Atspi', '2.0'); from gi.repository import Atspi; d = Atspi.get_desktop(0); "
           "print([(a.get_name(), [a.get_child_at_index(k).get_name() for k in range(a.get_child_count())]) "
           "for a in (d.get_child_at_index(i) for i in range(d.get_child_count())) if a])")
    said = []
    for command in (["xdotool", "search", "--onlyvisible", "--name", title], [sys.executable, "-c", see]):
        try:
            ran = subprocess.run(command, capture_output=True, text=True, timeout=10)
            said.append(f"{command[0]}: {ran.stdout.strip()} {ran.stderr.strip()[-400:]}")
        except (OSError, subprocess.TimeoutExpired) as error:
            said.append(repr(error))
    return "\n".join(said)


@contextmanager
def server(binary, log):
    with tempfile.TemporaryDirectory() as home:
        env = dict(os.environ, OPENFALL_HOME=home, OPENFALL_OVERLAY="0")
        with child([binary, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                   text=True, encoding="utf-8", env=env, stderr=subprocess.PIPE) as process:
            threading.Thread(target=lambda: log.extend(line.rstrip() for line in process.stderr),
                             daemon=True).start()
            yield Server(process)


def control(view, pattern):
    ids = [int(match[1]) for row in view["untrusted_elements"]
           if (match := re.fullmatch(r"#(\d+) " + pattern, row))]
    if len(ids) != 1:
        raise RuntimeError("expected one matching fixture control")
    return ids[0]


def exercise(binary, log):
    with fixture() as (title, state, _), server(binary, log) as client:
        hosted = isolated()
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


def isolated():
    return os.getenv("GITHUB_ACTIONS") == "true" and os.getenv("OPENFALL_FIXTURE_CI") == "1"


def observe(path, test, action=None):
    ack = None
    if action:
        ack = action + " " + letters(8)
        path.with_suffix(".new").write_text(ack)
        path.with_suffix(".new").replace(path.with_suffix(".cmd"))
    until = time.monotonic() + 1.5
    data = None
    while time.monotonic() < until:
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
            if (not ack or data["ack"] == ack) and test(data):
                return True
        except (OSError, ValueError):
            pass
        time.sleep(0.03)
    raise RuntimeError(f"unexpected window state {data}")


def placed(data, fraction):
    x, y, w, h = data["work"]
    return not data["minimized"] and all(abs(a - b) <= 16 for a, b in
        zip(data["frame"], (x, y, w * fraction, h), strict=True))


def timer(path, now):
    task, = json.loads(path.read_text(encoding="utf-8"))
    return (task["remind"] and task["spoken"] and not task["paused"] and
            not task.get("every") and abs(task["at"] - now - 300) < 5)


def pictures():
    if sys.platform == "win32":
        folder = Path.home() / "Pictures"
    else:
        folder = Path(subprocess.check_output(["xdg-user-dir", "PICTURES"], text=True, timeout=2).strip())
        if not folder.is_absolute() or folder == Path.home():
            folder = Path.home() / "Pictures"
    return set((folder / "Screenshots").glob("*.jpg"))


def picture(before):
    from PIL import Image, ImageGrab
    new, = pictures() - before
    with Image.open(new) as image:
        return image.size == ImageGrab.grab(all_screens=True).size and any(
            low < high for low, high in image.convert("RGB").getextrema())


def sound():
    if sys.platform == "win32":
        from comtypes import COMError
        from pycaw.pycaw import AudioUtilities
        try:
            device = AudioUtilities.GetSpeakers()
            if device is None:
                return None
            volume = device.EndpointVolume
        except COMError as error:
            if error.hresult & 0xffffffff in (0x80070490, 0x80070426, 0x88890010):
                return None
            raise
        return lambda: (round(volume.GetMasterVolumeLevelScalar() * 100), bool(volume.GetMute()))

    def call(*args):
        return subprocess.check_output(args, text=True, env=dict(os.environ, LC_ALL="C"),
                                       stderr=subprocess.PIPE, timeout=2).strip()

    def pulse():
        level = call("pactl", "get-sink-volume", "@DEFAULT_SINK@")
        return int(re.search(r"(\d+)%", level)[1]), call("pactl", "get-sink-mute", "@DEFAULT_SINK@").endswith("yes")

    def wire():
        level = call("wpctl", "get-volume", "@DEFAULT_AUDIO_SINK@")
        return round(float(level.split()[1]) * 100), "[MUTED]" in level

    for tool, read in [("wpctl", wire), ("pactl", pulse)]:
        if shutil.which(tool):
            try:
                read()
                return read
            except subprocess.CalledProcessError:
                pass
    return None


def request(binary, home, words, spoken, log):
    env = dict(os.environ, OPENFALL_HOME=home, OPENFALL_OVERLAY="0")
    if isolated():
        env["OPENFALL_ASKS"] = "voice"
    answer = []
    with child([binary, "run", "--provider", "local"], env=env, stdin=subprocess.PIPE,
               stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
               encoding="utf-8", errors="replace") as proc:
        def read(stream):
            for line in stream:
                log.append(line.rstrip())
                if stream is proc.stdout:
                    answer.append(line)
                elif isolated() and line.startswith("\x01confirm "):
                    n = json.loads(line.split(" ", 1)[1])["n"]
                    if type(n) is int and n > 0:
                        print(f"\x01yes {n}", file=proc.stdin, flush=True)

        readers = [threading.Thread(target=read, args=(s,), daemon=True)
                   for s in (proc.stdout, proc.stderr)]
        # Timers are spoken requests with no alternate hearings. EOF means Stop.
        print(("\x01also \n" if spoken else "") + words, file=proc.stdin, flush=True)
        for thread in readers:
            thread.start()
        try:
            status = proc.wait(timeout=5)
        finally:
            if proc.poll() is None:
                proc.kill()
            for thread in readers:
                thread.join(timeout=0.3)
        if status:
            raise RuntimeError(f"exit {status}")
    return "".join(answer).strip()


def field_facts():
    """What Windows tells of the field with the cursor, for when a request about its text fails."""
    facts = {}
    try:
        from pywinauto.uia_defines import IUIA
        api = IUIA()
        element = api.iuia.GetFocusedElement()
        facts.update(kind=element.CurrentControlType, class_name=element.CurrentClassName,
                     pid=element.CurrentProcessId)
        pattern = element.GetCurrentPattern(10014)
        facts["text_pattern"] = bool(pattern)
        if pattern:
            text = pattern.QueryInterface(api.UIA_dll.IUIAutomationTextPattern)
            whole = text.DocumentRange
            facts.update(text=whole.GetText(-1), read_only=str(whole.GetAttributeValue(40015)))
            chosen = text.GetSelection()
            facts["selections"] = [chosen.GetElement(n).GetText(-1) for n in range(chosen.Length)]
    except Exception as error:
        facts["error"] = repr(error)
    return facts


class Suite:
    def __init__(self, binary):
        self.binary = binary
        self.rows = []
        self.errors = []

    def fail(self, name, error, log=()):
        message = f"{name}: {error}\n" + "\n".join(log)
        if isolated():
            try:
                from PIL import ImageGrab
                folder = Path("desktop-failures")
                folder.mkdir(exist_ok=True)
                ImageGrab.grab(all_screens=True).save(folder / f"failure-{len(self.errors)+1}.png")
            except Exception as capture:
                message += f"\nScreen capture failed: {capture}"
        self.errors.append(message)

    def run(self, home, words, check, prepare=lambda: None, spoken=False):
        log = deque(maxlen=30)
        start = None
        elapsed = 0
        result = "PASS"
        try:
            setup = None
            try:
                before = prepare()
            except Exception as error:
                if not isolated():
                    raise
                setup = error
            start = time.perf_counter()
            try:
                answer = request(self.binary, home, words, spoken, log)
            finally:
                elapsed = time.perf_counter() - start
            if setup:
                raise RuntimeError(f"setup failed: {setup}")
            valid = check(before, answer)
            if elapsed > 3:
                raise RuntimeError("over 3 seconds")
            if not valid:
                raise RuntimeError("expected effect missing")
        except Exception as error:
            result = "FAIL" if start else "SETUP FAILED"
            self.fail(words, error, log)
        row = f"{result:<12} {elapsed:6.3f}s  {words}"
        self.rows.append(row)
        print(row, flush=True)

    def volume(self, run):
        try:
            read = sound()
        except Exception as error:
            self.fail("audio probe", error)
            return
        if not read:
            print("SKIP volume up, mute, set volume: no default sound device", flush=True)
            return
        # Give volume up room to move even on machines that start at 100%.
        run("set the volume to 40", lambda *_: read() == (40, False))
        run("volume up", lambda *_: read() == (52, False))
        run("mute the sound", lambda *_: read() == (52, True))
        run("set the volume to 30", lambda *_: read() == (30, False))

    def everyday(self, home, title, path, process, other):
        run = partial(self.run, home)
        state = partial(observe, path)
        text = "violet sky"
        run("click Count", lambda *_: state(lambda d: d["count"] == 1),
            lambda: state(lambda d: d["active"], "restore"))
        run("type " + text, lambda *_: state(lambda d: d["text"] == text),
            lambda: state(lambda d: d["active"], "field"))
        if sys.platform == "win32" and isolated():
            print("Field with the cursor:", field_facts(), flush=True)
        run("select all", lambda *_: state(lambda d: d["selected"] == [0, len(text)]))
        run("copy", lambda *_: state(lambda d: d["copied"] and d["text"] == text, "read"))
        run("paste", lambda *_: state(lambda d: d["text"] == text * 2),
            lambda: state(lambda d: len(set(d["selected"])) <= 1, "end"))
        run("scroll down", lambda *_: state(lambda d: d["top"] > 0),
            lambda: state(lambda d: d["top"] == 0, "list"))
        run("what is 15% of 80", lambda _, answer:
            re.fullmatch(rf"15% of 80 = {15 * 80 // 100}(?: 🧮)?(?: · \d+\.\ds)?", answer))
        later = Path(home) / "later.json"
        run("set a timer for 5 minutes", lambda now, _: timer(later, now), time.time, spoken=True)
        run("cancel the timer", lambda had, _: had and json.loads(later.read_text()) == [],
            lambda: later.exists() and timer(later, time.time()), spoken=True)
        self.volume(run)
        run("minimize the window", lambda *_: state(lambda d: d["minimized"]))
        run("maximize the window", lambda *_: state(lambda d: placed(d, 1)),
            lambda: state(lambda d: d["active"] and not d["minimized"], "restore"))
        run(f"put {title} on the left", lambda *_: state(lambda d: placed(d, .5)))
        run("take a screenshot", lambda before, _: picture(before), pictures)
        run(f"quit {title}", lambda *_: process.wait(timeout=1) == 0 and other[2].poll() is None,
            lambda: observe(other[1], lambda d: not d["minimized"], "restore"))

    def finish(self):
        print("\nResult         Time   Request", *self.rows, sep="\n", flush=True)
        if self.errors:
            print("\nFailures", *self.errors, sep="\n\n", flush=True)
            raise SystemExit(1)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    if sys.platform == "win32":
        import ctypes
        ctypes.windll.user32.SetProcessDpiAwarenessContext(-4)
    suite = Suite(sys.argv[1])
    try:
        with tempfile.TemporaryDirectory() as home, fixture() as sibling, fixture() as main:
            suite.everyday(home, *main, sibling)
    except Exception as error:
        suite.fail("window setup", error)
    try:
        log = deque(maxlen=30)
        exercise(sys.argv[1], log)
    except Exception as error:
        suite.fail("MCP type, click and cancel", error, log)
    suite.finish()
