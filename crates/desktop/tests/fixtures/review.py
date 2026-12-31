"""Exercise the first app consent dialog on an isolated hosted CI desktop."""
import sys
import time

import psutil


def consent(pid, responses):
    for _ in range(150):
        if not responses.empty():
            return False
        for process in psutil.Process(pid).children():
            try:
                args = process.cmdline()[1:]
            except psutil.NoSuchProcess:
                continue
            if args == ["--review"]:
                interact(process.pid)
                return True
        time.sleep(0.1)
    raise RuntimeError("missing fixture consent window")


def interact(pid):
    if sys.platform == "win32":
        from pywinauto import Application
        from pywinauto.keyboard import send_keys

        window = Application().connect(process=pid).window(title="Openfall")
        window.wait("visible", timeout=15)
        time.sleep(0.5)
        window.set_focus()
        window.click_input(coords=(100, 32))
        time.sleep(1)
        if window.rectangle().height() < 100 or not window.has_focus():
            raise RuntimeError("review did not expand")
        send_keys("{TAB}{TAB}{SPACE}", pause=0.25)
    else:
        import subprocess

        def xdo(*args):
            return subprocess.check_output(["xdotool", *args], timeout=15, text=True).strip()

        window = xdo("search", "--sync", "--all", "--onlyvisible", "--pid", str(pid), "--name", "^Openfall$")
        time.sleep(0.5)
        xdo("windowfocus", "--sync", window)
        xdo("mousemove", "--window", window, "100", "32", "click", "1")
        time.sleep(1)
        high = int(xdo("getwindowgeometry", "--shell", window).split("HEIGHT=")[1].split()[0])
        if high < 100 or xdo("getwindowfocus") != window:
            raise RuntimeError("review did not expand")
        xdo("key", "--delay", "250", "Tab", "Tab", "space")
