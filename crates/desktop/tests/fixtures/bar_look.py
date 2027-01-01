"""Uses the finished app as a new person would, with mouse, keys and voice, and keeps a picture of every step.

python bar_look.py <openfall program> <folder for the pictures>. Only for a throwaway computer: it speaks into
the microphone, records the screen and downloads the speech model.
"""
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from desktop import fixture

WINDOWS = sys.platform == "win32"
if WINDOWS:
    import win32con
    import win32gui
    import winsound
    from pywinauto import keyboard, mouse


def tool(*args):
    return subprocess.run(["xdotool", *map(str, args)], capture_output=True, text=True, timeout=10).stdout


def geometry(says):
    keys = ("Absolute upper-left X", "Absolute upper-left Y", "Width", "Height")
    at = [re.search(rf"{key}:\s+(-?\d+)", says) for key in keys]
    if all(at):
        return tuple(int(m[1]) for m in at)


def input_area(window):
    # xwininfo -shape gives window and border extents. The island sets just one ShapeInput rectangle.
    import ctypes as c

    class Rectangle(c.Structure):
        _fields_ = [("x", c.c_short), ("y", c.c_short), ("width", c.c_ushort), ("height", c.c_ushort)]

    x = c.CDLL("libX11.so.6")
    shape = c.CDLL("libXext.so.6")
    x.XOpenDisplay.restype = c.c_void_p
    display = c.c_void_p(x.XOpenDisplay(None))
    if not display:
        raise OSError("cannot open the X display")
    try:
        count, order = c.c_int(), c.c_int()
        shape.XShapeGetRectangles.restype = c.POINTER(Rectangle)
        rects = shape.XShapeGetRectangles(display, c.c_ulong(int(window)), 2, c.byref(count), c.byref(order))
        if rects:
            try:
                if count.value == 1:
                    r = rects[0]
                    return r.x, r.y, r.width, r.height
            finally:
                x.XFree(rects)
    finally:
        x.XCloseDisplay(display)


def visible(room, area):
    if area:
        x, y, width, height = area
        return room[0] + x, room[1] + y, width, height


def overlaps(a, b):
    x, y, w, h = a
    left, top, wide, high = b
    return x < left + wide and left < x + w and y < top + high and top < y + h


def place(title="Openfall", small=True):
    """Left, top, width and height of what is inside a window. The island and the settings share a name."""
    found = []
    if WINDOWS:
        def look(window, _):
            if win32gui.IsWindowVisible(window) and win32gui.GetWindowText(window) == title:
                _, _, wide, high = win32gui.GetClientRect(window)
                found.append((*win32gui.ClientToScreen(window, (0, 0)), wide, high))
        win32gui.EnumWindows(look, None)
    else:
        for window in tool("search", "--onlyvisible", "--name", f"^{title}$").split():
            says = subprocess.run(["xwininfo", "-id", window], capture_output=True, text=True, timeout=10).stdout
            at = geometry(says)
            if at and title == "Openfall" and small and at[2] < 600:
                at = visible(at, input_area(window))
            if at:
                found.append(at)
    return next((f for f in found if small is None or (f[2] < 600) == small), None)


def reply():
    return place("Openfall says", None)


def here():
    """Where the island is. While it changes its size it can be away for a moment."""
    for _ in range(20):
        if at := place():
            return at
        time.sleep(0.1)
    raise RuntimeError("the island is gone")


def click(x, y):
    if WINDOWS:
        # A hand comes over other places. A pointer that is suddenly back on the same dot is not noticed by the window.
        for off in (6, 3, 0):
            mouse.move(coords=(int(x) + off, int(y)))
            time.sleep(0.03)
        mouse.click(coords=(int(x), int(y)))
    else:
        tool("mousemove", int(x), int(y), "click", 1)


def forward(title):
    """The test window in front of all others but the island."""
    if WINDOWS:
        window = win32gui.FindWindow(None, title)
        win32gui.ShowWindow(window, win32con.SW_MINIMIZE)
        win32gui.ShowWindow(window, win32con.SW_RESTORE)
        time.sleep(0.8)


def aside(title):
    """The test window beside the island: a card of it over the field would take the click."""
    if WINDOWS:
        window = win32gui.FindWindow(None, title)
        left, top, right, bottom = win32gui.GetWindowRect(window)
        win32gui.MoveWindow(window, 10, 360, right - left, bottom - top, True)
    else:
        for window in tool("search", "--onlyvisible", "--name", f"^{title}$").split():
            tool("windowmove", window, 10, 360)
    time.sleep(0.8)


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


def hold(down):
    """The keys for typing by voice."""
    if WINDOWS:
        way = "down" if down else "up"
        keyboard.send_keys("".join(f"{{{k} {way}}}" for k in ("VK_CONTROL", "VK_MENU", "SPACE")))
    else:
        tool("keydown" if down else "keyup", "ctrl", "alt", "space")


def say(text):
    """Into the microphone, which hears what this computer plays."""
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        sound = str(Path(folder) / "said.wav")
        if WINDOWS:
            subprocess.run(["powershell", "-NoProfile", "-Command", "Add-Type -AssemblyName System.Speech; $s = New-Object "
                            f"System.Speech.Synthesis.SpeechSynthesizer; $s.SetOutputToWaveFile('{sound}'); $s.Speak('{text}'); $s.Dispose()"],
                           check=True, timeout=60)
            winsound.PlaySound(sound, winsound.SND_FILENAME)
        else:
            subprocess.run(["espeak-ng", "-v", "en-us", "-s", "140", "-w", sound, text], check=True, timeout=60)
            subprocess.run(["paplay", sound], check=True, timeout=60)


class Look:
    def __init__(self, folder):
        self.folder, self.wrong, self.count, self.app = Path(folder), [], 0, None
        self.folder.mkdir(parents=True, exist_ok=True)

    def until(self, what, check, seconds=15):
        end = time.time() + seconds
        while time.time() < end:
            try:
                if check():
                    return True
            except (TypeError, ValueError, OSError):  # In this moment there is no window, or half a file.
                pass
            time.sleep(0.1)
        self.wrong.append(f"{what}: {place()}")
        self.picture("wrong-" + what.replace(" ", "-"))
        self.stacks()
        return False

    def stacks(self):
        """What every thread of the app does in this moment, the first time something goes wrong."""
        tool_path = Path(r"C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe")
        said = self.folder / "stacks.txt"
        if WINDOWS and self.app and tool_path.exists() and not said.exists():
            with open(said, "w") as out:
                subprocess.run([tool_path, "-pv", "-p", str(self.app), "-c", "~*k 40;q"], stdout=out, stderr=out, timeout=90)

    def picture(self, name, wait=0.6):
        time.sleep(wait)
        self.count += 1
        image = ImageGrab.grab().convert("RGB")
        image.save(self.folder / f"{self.count:02}-{name}.png")
        if max(high for _, high in image.resize((32, 32)).getextrema()) < 40:
            self.wrong.append(f"{name}: the whole screen is black")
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


def hears():
    """Whether this computer has a microphone at all."""
    if WINDOWS:
        import ctypes
        return ctypes.windll.winmm.waveInGetNumDevs() > 0
    return True


def middle():
    """Into the field: the first click opens it when it is closed."""
    for _ in range(2):
        left, top, wide, _ = here()
        click(left + wide / 2, top + 22)
        time.sleep(0.8)


def microphone():
    """The listening line stretches to the right. A notice only widens the window."""
    left, top, wide, high = here()
    x = wide - 22 if wide >= 158 and high < 70 else wide / 2 + 22
    click(left + x, top + 22)


def ask(text):
    """Opens the field and writes it there."""
    middle()
    write(text)
    time.sleep(0.5)
    press("Return")


def movies():
    return {p for d in ("Videos", "Movies", "Desktop") for p in (Path.home() / d).glob("**/Screen Recording*.*")}


def welcome(look):
    if not look.until("no welcome", lambda: place("Welcome to Openfall", False), 30):
        return
    for step in (1, 2, 3):
        look.picture(f"welcome-{step}", 1.5 if step == 1 else 1.2)
        left, top, wide, high = place("Welcome to Openfall", False)
        click(left + wide * 342 / 880, top + high * 514 / 560)
    look.until("welcome does not end", lambda: not place("Welcome to Openfall", False))
    look.island("after-welcome")


def everyday(look):
    middle()
    write("what is 12 times 9")
    look.island("typed")
    press("Return")
    if look.until("no answer", reply, 20):
        look.island("answer")
        answer, island = reply(), here()
        if not answer or overlaps(answer, island):
            look.wrong.append(f"answer missing or over the island: {answer}, {island}")
        # An idle desktop gives the person up to thirty seconds to come back.
        look.until("answer stays", lambda: not reply(), 36)
    screen = ImageGrab.grab().size
    click(screen[0] * 0.05, screen[1] * 0.75)
    look.until("does not get small", lambda: place()[2] < 160, 25)
    look.island("small")


def settings(look):
    ask("open Openfall settings")
    if not look.until("no settings", lambda: place("Openfall", False)):
        return
    for i, name in enumerate(("activity", "agent", "voice", "shortcut-and-look", "tasks", "memory", "connections", "updates-and-bar")):
        left, top, wide, high = place("Openfall", False)
        click(left + wide * 107 / 820, top + high * (75 + 32 * i) / 600)
        look.picture(f"settings-{name}")
    left, top, _, _ = place("Openfall", False)
    click(left + 500, top + 12)
    if WINDOWS:
        keyboard.send_keys("%{F4}")
    else:
        tool("key", "alt+F4")
    look.until("settings do not close", lambda: not place("Openfall", False))


def recording(look):
    before = movies()
    ask("record my screen for 4 seconds")
    look.picture("records")  # On Windows the island is not in pictures while it records.
    if look.until("no recording", lambda: any(p.stat().st_size > 5000 for p in movies() - before), 40):
        look.until("does not say that it is saved", reply, 30)
        time.sleep(1)
        look.island("recorded")


def watching(look, state, window, title):
    forward(title)
    ask("watch me")
    look.island("watches")
    click(*window)
    write("violet sky")
    look.picture("watched")
    look.until("does not reach the field", lambda: "violet" in json.loads(state.read_text(encoding="utf-8"))["text"])
    ask("stop watching")
    look.picture("stops-watching")
    look.until("nothing learned", lambda: place()[3] > 130, 30)
    look.island("learned")
    left, top, _, high = here()
    click(left + 242, top + high - 32)
    look.until("what was typed is not learned", lambda: any("violet sky" in p.read_text(encoding="utf-8", errors="ignore") for p in look.home.glob("routines/*")))
    look.picture("saved")
    look.until("saved notice stays", lambda: place()[3] < 70, 20)


def speaking(look, state, window, title):
    forward(title)
    microphone()
    if not hears():
        look.until("says nothing about the missing microphone", lambda: place()[3] > 70)
        look.island("no-microphone")
        print("NOT TRIED: hearing and typing by voice, this computer has no microphone")
        return
    if not look.until("no question about the speech model", reply):
        return
    time.sleep(0.5)
    look.island("speech-model")
    left, top, _, high = reply()
    click(left + 84, top + high - 48)  # Its window is 22 points larger all around, for the shadow.
    look.until("the question stays", lambda: not reply(), 5)
    look.picture("speech-downloads", 1.5)
    look.until("speech model does not come", lambda: any(p.stat().st_size > 50_000_000 for p in look.home.rglob("*.bin")), 240)
    time.sleep(3)
    look.island("listens")
    say("Openfall. What is twelve times nine?")
    look.until("does not hear", reply, 40)
    look.island("heard")
    microphone()
    middle()
    press("Escape")  # What it says does not hide the window.
    time.sleep(0.5)
    click(*window)
    time.sleep(1)
    hold(True)
    time.sleep(1.2)
    say("The meeting is on Monday morning.")
    look.picture("types-by-voice", 0.2)
    time.sleep(0.5)
    hold(False)
    look.until("does not type what is said", lambda: "monday" in json.loads(state.read_text(encoding="utf-8"))["text"].lower(), 40)
    look.picture("typed-by-voice")


def drivers(pid):
    """The graphics drivers a program draws with. Real ones turn see-through windows black, so there must be none.
    The screen recorder of Windows loads Direct3D: that one draws nothing."""
    import psutil
    names = {Path(m.path).name.lower() for m in psutil.Process(pid).memory_maps()}
    return sorted(n for n in names if n.startswith(("opengl32", "libgallium", "vulkan")))


def widest(pid):
    """The largest window of a program, as a part of the screen."""
    import win32process
    most, screen = [0], ImageGrab.grab().size
    def see(window, _):
        if win32gui.IsWindowVisible(window) and win32process.GetWindowThreadProcessId(window)[1] == pid:
            left, top, right, bottom = win32gui.GetWindowRect(window)
            most.append((right - left) * (bottom - top) / (screen[0] * screen[1]))
    win32gui.EnumWindows(see, None)
    return max(most)


def kept_out(pid):
    """Whether what a program draws over the screen is there, and left out of screenshots."""
    import ctypes
    import win32process
    said = []
    def see(window, _):
        # The program has an empty window for its messages as well.
        if win32gui.GetWindowText(window) == "Openfall overlay" and win32process.GetWindowThreadProcessId(window)[1] == pid:
            how = ctypes.c_uint(0)
            ctypes.windll.user32.GetWindowDisplayAffinity(window, ctypes.byref(how))
            left, top, right, bottom = win32gui.GetWindowRect(window)
            said.append(how.value == 0x11 and win32gui.IsWindowVisible(window) and right - left > 20 and bottom - top > 20)
    win32gui.EnumWindows(see, None)
    return bool(said) and all(said)


def quick(seconds):
    """Pictures as fast as they come."""
    end = time.time() + seconds
    while time.time() < end:
        yield ImageGrab.grab().convert("RGB")


def switching(look, title):
    """Other windows come and go: the island stays as it is."""
    if not WINDOWS:
        return
    click(ImageGrab.grab().size[0] * 0.05, ImageGrab.grab().size[1] * 0.9)
    look.until("does not rest", lambda: place()[2] < 160, 25)
    time.sleep(1.5)
    left, top, wide, high = here()
    part = (left + wide // 2 - 30, top + 6, left + wide // 2 + 30, top + 38)
    before = ImageGrab.grab().convert("RGB").crop(part).tobytes()
    window, worst, count = win32gui.FindWindow(None, title), 0, 0
    for turn in range(6):
        win32gui.ShowWindow(window, win32con.SW_MINIMIZE if turn % 2 == 0 else win32con.SW_RESTORE)
        for image in quick(0.7):
            now, count = image.crop(part).tobytes(), count + 1
            worst = max(worst, sum(abs(a - b) > 40 for a, b in zip(before, now)) / len(before))
    print(f"windows switched: {count} pictures, at most {worst:.1%} of the island changed")
    if worst > 0.03:
        look.wrong.append(f"the island flickers when windows change: {worst:.1%}")
    if found := drivers(look.app):
        look.wrong.append(f"the island uses a graphics driver: {found}")
    look.island("switched")


def pointing(look, program, env):
    """What it draws over the screen while it works lies there alone: the rest of the screen stays as it is."""
    if not WINDOWS:
        return
    before = ImageGrab.grab().convert("RGB")
    wide, high = before.size
    helper = subprocess.Popen([program, "--overlay"], env=env, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, text=True)
    def tell(**what):
        helper.stdin.write(json.dumps(what) + "\n")
        helper.stdin.flush()
    worst, most, count, seen, found = 0, 0, 0, 0, []
    small = before.resize((160, 100))
    try:
        time.sleep(1)
        for turn in range(5):
            tell(ev="aim", text="Opening the page", rect=[wide * (0.2 + 0.12 * turn), high * (0.3 + 0.08 * turn), 120, 40])
            for image in quick(0.8):
                now, count = image.resize((160, 100)), count + 1
                other = sum(max(abs(a - b) for a, b in zip(p, q)) > 40 for p, q in zip(small.getdata(), now.getdata())) / 16000
                worst, seen, most = max(worst, other), seen + (other > 0.001), max(most, widest(helper.pid))
            if turn == 2:
                look.picture("points", 0)
                found = drivers(helper.pid)
        helper.stdin.close()
        for image in quick(4.5):
            now, count = image.resize((160, 100)), count + 1
            worst = max(worst, sum(max(abs(a - b) for a, b in zip(p, q)) > 40 for p, q in zip(small.getdata(), now.getdata())) / 16000)
    finally:
        try:
            helper.wait(6)
        except subprocess.TimeoutExpired:
            look.wrong.append("what it draws over the screen stays there")
            helper.kill()
    print(f"pointed: {count} pictures, at most {worst:.1%} of the screen changed, the largest window {most:.1%} of it")
    if not seen:
        look.wrong.append("nothing is seen of the pointer")
    if worst > 0.08 or most > 0.5:
        look.wrong.append(f"it covers the screen while it points: {worst:.1%} changed, a window of {most:.1%}")
    # As on a real computer: not to be seen in screenshots, and not told so again and again.
    hidden = {k: v for k, v in env.items() if k not in ("OPENFALL_SHOWN", "OPENFALL_OVERLAY_IN_CAPTURES")}
    helper = subprocess.Popen([program, "--overlay"], env=hidden, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, text=True)
    try:
        tell(ev="aim", text="Not in pictures", rect=[wide * 0.7, high * 0.6, 120, 40])
        look.until("the pointer is not hidden from screenshots", lambda: kept_out(helper.pid))
        now = look.picture("hidden").resize((160, 100))
        if sum(max(abs(a - b) for a, b in zip(p, q)) > 40 for p, q in zip(small.getdata(), now.getdata())) > 8:
            look.wrong.append("hidden from screenshots it leaves a mark in them")
    finally:
        helper.kill()
    if found:
        look.wrong.append(f"the pointer uses a graphics driver: {found}")
    look.picture("pointed")


def run(program, look):
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home, fixture() as (title, state, _):
        env = {k: v for k, v in os.environ.items() if not k.endswith("_API_KEY")}
        env |= {"OPENFALL_HOME": home, "OPENFALL_SHOWN": "1", "OPENFALL_OVERLAY_IN_CAPTURES": "1"}
        (Path(home) / "learn-by-watching").touch()
        print(subprocess.run([program, "agents"], env=env, capture_output=True, text=True, timeout=60).stdout[:6000])
        with open(look.folder / "said.txt", "w") as said:
            process = subprocess.Popen([program], env=env, stdout=said, stderr=said)
        look.app, look.home = process.pid, Path(home)
        try:
            if not look.until("no window", place, 30):
                return
            aside(title)
            inside = place(title, True) or place(title, False)
            window = (inside[0] + 60, inside[1] + 11) if inside else (300, 500)
            for step in (welcome, everyday, lambda l: switching(l, title), lambda l: pointing(l, program, env), settings, recording, lambda l: watching(l, state, window, title), lambda l: speaking(l, state, window, title)):
                try:
                    step(look)
                except Exception as error:  # The next step is to be seen as well.
                    look.wrong.append(f"{getattr(step, '__name__', 'step')}: {error!r}")
                    look.picture("broken")
                if process.poll() is not None:
                    look.wrong.append(f"Openfall ended by itself with {process.returncode}")
                    return
        finally:
            process.kill()
            process.wait()


if __name__ == "__main__":
    from PIL import ImageGrab

    look = Look(sys.argv[2])
    run(str(Path(sys.argv[1]).resolve()), look)
    print("\n".join(look.wrong) or "The app looks and works as it should.")
    sys.exit(bool(look.wrong))
