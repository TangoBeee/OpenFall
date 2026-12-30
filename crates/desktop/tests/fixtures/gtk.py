import json
import sys
from pathlib import Path

import gi

gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GLib, Gtk

state = Path(sys.argv[1])
command = state.with_suffix(".cmd")
window = Gtk.Window(title=sys.argv[2])
window.set_default_size(420, 320)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
entry = Gtk.Entry()
button = Gtk.Button(label="Count")
scroll = Gtk.ScrolledWindow()
rows = Gtk.ListStore(str)
for i in range(100):
    rows.append([f"Row {i}"])
items = Gtk.TreeView(model=rows)
items.append_column(Gtk.TreeViewColumn("List", Gtk.CellRendererText(), text=0))
scroll.add(items)
clipboard = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
count = 0
last = ""


def click(_):
    global count
    count += 1
    button.set_label(f"Count {count}")


def record():
    global last
    if command.exists():
        last = command.read_text()
        command.unlink()
        action = last.split()[0]
        if action == "restore":
            window.deiconify()
            window.present()
        elif action == "list":
            items.grab_focus()
            items.set_cursor(Gtk.TreePath.new_first())
        elif action == "field":
            entry.grab_focus()
            entry.set_position(-1)
            clipboard.set_text("blank", -1)
        elif action == "end":
            entry.set_position(-1)
    native = window.get_window()
    frame = native.get_frame_extents()
    work = native.get_display().get_monitor_at_window(native).get_workarea()
    rect = lambda r: [r.x, r.y, r.width, r.height]
    state.write_text(json.dumps(dict(
        ack=last, count=count, text=entry.get_text(), selected=list(entry.get_selection_bounds()),
        copied=last.startswith("read ") and clipboard.wait_for_text() == entry.get_text(),
        top=scroll.get_vadjustment().get_value(), frame=rect(frame), work=rect(work),
        active=window.is_active(), minimized=bool(native.get_state() & Gdk.WindowState.ICONIFIED))))
    return True


button.connect("clicked", click)
box.pack_start(entry, False, False, 0)
box.pack_start(button, False, False, 0)
box.pack_start(scroll, True, True, 0)
window.add(box)
window.connect("destroy", Gtk.main_quit)
window.show_all()
window.present()
entry.grab_focus()
GLib.timeout_add(40, record)
Gtk.main()
