"""Small StatusNotifier host for the private dbus-run-session X11 test only."""
from pathlib import Path
import sys
import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

WATCH = "org.kde.StatusNotifierWatcher"
ITEM = "org.kde.StatusNotifierItem"
PROPS = "org.freedesktop.DBus.Properties"
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
loop = GLib.MainLoop()
out = Path(sys.argv[1])


class Host(dbus.service.Object):
    @dbus.service.method(WATCH, in_signature="s")
    def RegisterStatusNotifierItem(self, name):
        GLib.timeout_add(150, inspect_item, name)

    @dbus.service.method(PROPS, in_signature="ss", out_signature="v")
    def Get(self, interface, key):
        assert interface == WATCH and key == "IsStatusNotifierHostRegistered"
        return dbus.Boolean(True)


def inspect_item(name):
    item = bus.get_object(name, "/StatusNotifierItem")
    props = dbus.Interface(item, PROPS)
    assert props.Get(ITEM, "Title") == "NekoPix"
    icons = props.Get(ITEM, "IconPixmap", byte_arrays=True)
    assert len(icons) == 3
    assert all(w * h * 4 == len(data) for w, h, data in icons)
    path = props.Get(ITEM, "Menu")
    menu = dbus.Interface(bus.get_object(name, path), "com.canonical.dbusmenu")
    _, (_, _, entries) = menu.GetLayout(0, 1, [])
    labels = {str(fields.get("label", "")): i for i, fields, _ in entries}
    assert {"区域截图", "贴图管理", "退出 NekoPix"} <= labels.keys()
    (out / "tray.txt").write_text("\n".join(labels), encoding="utf-8")
    menu.Event(labels["贴图管理"], "clicked", dbus.Int32(0, variant_level=1), 0)
    loop.quit()
    return False


watcher = Host(dbus.service.BusName(WATCH, bus=bus), "/StatusNotifierWatcher")
loop.run()
