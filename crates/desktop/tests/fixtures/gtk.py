import sys
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

state = Path(sys.argv[1])
window = Gtk.Window(title=sys.argv[2])
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
entry = Gtk.Entry()
button = Gtk.Button(label="Count")
count = 0


def record(_):
    state.write_text(f"{count}:{entry.get_text()}", encoding="utf-8")


def click(_):
    global count
    count += 1
    button.set_label(f"Count {count}")
    record(None)


entry.connect("changed", record)
button.connect("clicked", click)
box.add(entry)
box.add(button)
window.add(box)
window.connect("destroy", Gtk.main_quit)
window.show_all()
entry.grab_focus()
record(None)
Gtk.main()
