"""Synthetic GTK 3 clipboard publisher for the private Xvfb tests."""
from pathlib import Path
import os
import sys
import time

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GLib, Gtk

out = Path(os.environ["results"])
assert os.environ["HOME"] == str(out / "home")
mode = sys.argv[1]
owner = Gtk.Invisible()
owner.realize()
selection = Gdk.SELECTION_CLIPBOARD
formats = {
    "mixed": ["UTF8_STRING", "image/jpeg", "image/png"],
    "bad": ["image/png", "image/jpeg"],
    "wrong": ["image/png", "UTF8_STRING"],
    "delay": ["image/png"],
}[mode]


def offer(_window, data, index, _timestamp):
    name = formats[index]
    print(name, flush=True)
    if mode == "delay":
        # The owner itself is slow. Other test clients and the X server run.
        time.sleep(3)
    if mode == "wrong" or name == "UTF8_STRING":
        data.set(Gdk.Atom.intern("UTF8_STRING", False), 8, b"Text from GTK")
        return
    if mode == "bad" and name == "image/png":
        payload = b"This payload does not match its declared MIME."
    else:
        payload = (out / ("shape.png" if name == "image/png" else "shape.jpg")).read_bytes()
    data.set(data.get_target(), 8, payload)


owner.connect("selection-get", offer)
owner.connect("selection-clear-event", lambda *_: Gtk.main_quit())
for i, target in enumerate(formats):
    Gtk.selection_add_target(owner, selection, Gdk.Atom.intern(target, False), i)
assert Gtk.selection_owner_set(owner, selection, Gdk.CURRENT_TIME)
print("ready", flush=True)
GLib.timeout_add_seconds(20, Gtk.main_quit)
Gtk.main()
