"""Starts the real bar as a new person would, uses it with mouse and keys, and keeps a picture of every step.

python bar_look.py <openfall program> <folder for the pictures>. Use a dedicated desktop.
"""
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from PIL import ImageGrab

WINDOWS = sys.platform == "win32"
if WINDOWS:
    import win32gui
    from pywinauto import keyboard, mouse


def tool(*args):
    return subprocess.run(["xdotool", *map(str, args)], capture_output=True, text=True, timeout=10).stdout


def place(title="Openfall"):
    """Left, top, width and height of the window, or None."""
    if WINDOWS:
        window = win32gui.FindWindow(None, title)
        if not window or not win32gui.IsWindowVisible(window):
            return None
        left, top, right, bottom = win32gui.GetWindowRect(window)
        return left, top, right - left, bottom - top
    for window in tool("search", "--onlyvisible", "--name", f"^{title}$").split():
        lines = dict(line.split("=") for line in tool("getwindowgeometry", "--shell", window).split() if "=" in line)
        return tuple(int(lines[k]) for k in ("X", "Y", "WIDTH", "HEIGHT"))
    return None


def click(x, y, button="left"):
    if WINDOWS:
        mouse.click(button=button, coords=(int(x), int(y)))
    else:
        tool("mousemove", int(x), int(y), "click", 3 if button == "right" else 1)


def write(text):
    if WINDOWS:
        keyboard.send_keys(text, with_spaces=True, pause=0.02)
    else:
        tool("type", "--delay", 20, text)


def press(key):
    if WINDOWS:
        keyboard.send_keys({"Return": "{ENTER}", "Escape": "{ESC}"}[key])
    else:
        tool("key", key)


class Look:
    def __init__(self, folder):
        self.folder, self.wrong, self.count = Path(folder), [], 0
        self.folder.mkdir(parents=True, exist_ok=True)

    def until(self, what, check, seconds=15):
        end = time.time() + seconds
        while time.time() < end:
            if check():
                return True
            time.sleep(0.1)
        self.wrong.append(f"{what}: {place()}")
        return False

    def picture(self, name):
        time.sleep(0.6)
        self.count += 1
        image = ImageGrab.grab().convert("RGB")
        image.save(self.folder / f"{self.count:02}-{name}.png")
        return image

    def island(self, name):
        """The island hangs in the middle, is black, and beside its round end one sees what is under it."""
        image, at = self.picture(name), place()
        if not at:
            self.wrong.append(f"{name}: no window")
            return
        left, top, wide, _ = at
        if abs(left + wide / 2 - image.width / 2) > 3 or top > 40:
            self.wrong.append(f"{name}: not at the top middle: {at} of {image.size}")
        if max(image.getpixel((left + wide // 2 + 8, top + 9))) > 60:
            self.wrong.append(f"{name}: no island at {at}")
        if max(image.getpixel((left + 1, top + 1))) < 25:
            self.wrong.append(f"{name}: a black box around it")


def run(program, look, ai):
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home:
        env = {k: v for k, v in os.environ.items() if not k.endswith("_API_KEY")}
        env |= {"OPENFALL_HOME": home, "OPENFALL_SHOWN": "1"}
        if ai:
            env["OPENAI_API_KEY"] = "sk-made-up-for-a-picture"
        with open(look.folder / f"said-{'ai' if ai else 'new'}.txt", "w") as said:
            process = subprocess.Popen([program], env=env, stdout=said, stderr=said)
        name = "ai" if ai else "new"
        try:
            if not look.until("no window", place, 30):
                look.picture(f"{name}-nothing")
                return
            look.until("no first words", lambda: place()[3] > 90)
            look.island(f"{name}-first-start")
            if ai:
                return
            left, top, wide, _ = place()
            click(left + wide / 2, top + 22)
            write("what is 12 times 9")
            look.island("typed")
            press("Return")
            time.sleep(2.5)
            look.island("answer")
            screen = ImageGrab.grab().size
            click(screen[0] * 0.2, screen[1] * 0.75)
            look.until("does not get small", lambda: place()[2] < 160, 25)
            look.island("small")
            left, top, wide, _ = place()
            click(left + wide / 2, top + 22)
            look.until("does not open", lambda: place()[2] > 300)
            look.island("open")
            left, top, _, _ = place()
            click(left + 23, top + 24)
            time.sleep(1)
            look.island("menu")
            click(left + 90, top + 113)
            time.sleep(2.5)
            look.picture("settings")
        finally:
            process.kill()
            process.wait()


if __name__ == "__main__":
    look = Look(sys.argv[2])
    for ai in (False, True):
        run(sys.argv[1], look, ai)
    print("\n".join(look.wrong) or "The bar looks and works as it should.")
    sys.exit(bool(look.wrong))
