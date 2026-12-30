"""Native widget, browser-content and drag-source fixtures for X11 tests."""
import sys
from pathlib import Path

kind = sys.argv[1]
text = "Drag  ·  2048"
title = "Widget-" + kind
if kind == "qt":
    from PyQt5 import QtWidgets, QtCore
    qt = QtWidgets.QApplication(["fixture"])
    if sys.argv[2:] == ["--paste"]:
        image = qt.clipboard().image()
        print(f"{image.width()}x{image.height()}")
        sys.exit(0)
    window = QtWidgets.QWidget()
    window.setWindowFlags(QtCore.Qt.FramelessWindowHint)
    window.setWindowTitle(title)
    window.resize(368, 272)
    window.move(24, 111)
    button = QtWidgets.QPushButton(text, window)
    window.setStyleSheet("QWidget{background:#eef4fa} QPushButton {border:none;color:white;background:#077a69;font-size:17px}")
    button.setGeometry(64, 100, 220, 68)
    window.show()
    qt.exec_()
else:
    import gi
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gtk, Gdk
    if sys.argv[2:] == ["--paste"]:
        image = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_image()
        print(f"{image.get_width()}x{image.get_height()}")
        sys.exit(0)
    window = Gtk.Window(title=title)
    window.set_decorated(False)
    window.set_default_size(368, 272)
    window.move(24, 111)
    if kind == "web":
        gi.require_version("WebKit2", "4.0")
        from gi.repository import WebKit2
        view = WebKit2.WebView()
        view.get_settings().set_enable_javascript(False)
        view.load_html("""<!doctype html><body style="background:#eef4fa"><button style="position:absolute;left:64px;top:100px;width:220px;height:68px;background:#077a69;color:white;font:17px sans-serif;border:0">Drag · 2048</button></body>""", None)
        window.add(view)
    else:
        box = Gtk.Fixed()
        window.add(box)
        button = Gtk.Button(label=text)
        button.set_size_request(220, 68)
        box.put(button, 64, 100)
        provider = Gtk.CssProvider()
        provider.load_from_data(b"window {background:#eef4fa;} button,button:hover,button:active {border:none;background:#077a69;color:white;font-size:17px;box-shadow:none;border-radius:0;}")
        Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_USER)
        if len(sys.argv) >= 3:
            uri = Path(sys.argv[2]).resolve().as_uri()
            targets = [Gtk.TargetEntry.new("text/uri-list", 0, 1)]
            button.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, targets, Gdk.DragAction.COPY)
            def provide(widget, context, selection, info, moment):
                selection.set_uris([uri])
                print("DND sent", flush=True)
            button.connect("drag-data-get", provide)
    window.connect('destroy', Gtk.main_quit)
    window.show_all()
    Gtk.main()
