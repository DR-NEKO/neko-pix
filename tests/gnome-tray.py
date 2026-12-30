"""Inspect a real AppIndicators menu on the private GNOME Shell test desktop."""
import os
from pathlib import Path
import sys
import time

import dbus
import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

# Extension toggles must only touch the isolated, in-memory smoke-test shell.
out = Path(os.environ["results"])
if not (
    os.environ["HOME"] == str(out / "home")
    and os.environ["XDG_RUNTIME_DIR"] == str(out / "run")
    and os.environ["DBUS_SYSTEM_BUS_ADDRESS"] == os.environ["DBUS_SESSION_BUS_ADDRESS"]
    and os.environ["GSETTINGS_BACKEND"] == "memory"
):
    sys.exit("Run inside tests/smoke-x11.sh only")

SHELL = "org.gnome.Shell"
EXTENSIONS = SHELL + ".Extensions"
WATCH = "org.kde.StatusNotifierWatcher"
ITEM = "org.kde.StatusNotifierItem"
UUID = "ubuntu-appindicators@ubuntu.com"
bus = dbus.SessionBus()


def extension(active):
    api = dbus.Interface(bus.get_object(SHELL, "/org/gnome/Shell"), EXTENSIONS)
    try:
        info = api.GetExtensionInfo(UUID)
    except dbus.DBusException:
        api = dbus.Interface(
            bus.get_object(EXTENSIONS, "/org/gnome/Shell/Extensions"), EXTENSIONS
        )
        info = api.GetExtensionInfo(UUID)
    if not info:
        sys.exit("Install gnome-shell-extension-appindicator in the test desktop")
    if (info["state"] == 1) != active:
        toggle = api.EnableExtension if active else api.DisableExtension
        if not toggle(UUID):
            sys.exit(f"Unable to toggle {UUID}")
    for _ in range(60):
        info = api.GetExtensionInfo(UUID)
        if (info["state"] == 1) == active and bus.name_has_owner(WATCH) == active:
            if active and bus.get_name_owner(WATCH) != bus.get_name_owner(SHELL):
                sys.exit("StatusNotifierWatcher is not hosted by GNOME Shell")
            print(UUID, "online" if active else "offline")
            return
        time.sleep(0.15)
    sys.exit(f"Unexpected extension state {info}")


def properties(name, path):
    return dbus.Interface(bus.get_object(name, path), dbus.PROPERTIES_IFACE)


def layout(required):
    props = properties(WATCH, "/StatusNotifierWatcher")
    seen = {}
    for _ in range(80):
        peers = props.Get(WATCH, "RegisteredStatusNotifierItems")
        found = []
        for entry in peers:
            sender, sep, path = str(entry).partition("/")
            path = "/" + path if sep else "/StatusNotifierItem"
            item = properties(sender, path)
            if item.Get(ITEM, "Id") != "neko-pix":
                continue
            menu = dbus.Interface(
                bus.get_object(sender, item.Get(ITEM, "Menu")),
                "com.canonical.dbusmenu",
            )
            found.append(menu)
        if len(found) > 1:
            sys.exit("Duplicate tray entries")
        if found:
            _, (_, _, entries) = found[0].GetLayout(0, 1, [])
            seen = {str(args["label"]) for _, args, _ in entries if "label" in args}
            if set(required) <= seen:
                print(" / ".join(sorted(seen)))
                return
        time.sleep(0.15)
    sys.exit(f"Missing menu entries {required}. Last seen {seen}")


def walk(node):
    if not node:
        return
    yield node
    for index in range(node.get_child_count()):
        yield from walk(node.get_child_at_index(index))


def find(labels):
    desk = Atspi.get_desktop(0)
    found = {}
    for i in range(desk.get_child_count()):
        shell = desk.get_child_at_index(i)
        if shell.get_name() != "gnome-shell":
            continue
        for node in walk(shell):
            name = node.get_name()
            if name not in labels:
                continue
            r = node.get_extents(Atspi.CoordType.SCREEN)
            if r.width > 0 and r.height > 0:
                found[name] = (r.x, r.y, r.width, r.height)
    if set(found) != set(labels):
        sys.exit(f"Missing Shell actors {set(labels) - set(found)}")
    for name in labels:
        print(*found[name], name)


if __name__ == "__main__":
    command, *args = sys.argv[1:]
    if command in ("enable", "disable"):
        extension(command == "enable")
    elif command == "layout":
        layout(args)
    elif command == "find":
        find(args)
    else:
        sys.exit("Unknown command")
