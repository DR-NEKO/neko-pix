"""Isolated GTK and Qt clients verifying native paste of an actual image."""
import sys
if sys.argv[1] == "qt":
    from PyQt5 import QtWidgets
    app = QtWidgets.QApplication(["PasteSink"])
    class Editor(QtWidgets.QTextEdit):
        def insertFromMimeData(self, data):
            if data.hasImage():
                image = data.imageData()
                print(f"accepted {image.width()}x{image.height()}",flush=True)
            super().insertFromMimeData(data)
    editor=Editor()
    editor.setWindowTitle("Paste demo")
    editor.resize(384,248)
    editor.move(38,420)
    editor.show()
    app.exec_()
else:
    import gi
    gi.require_version("Gtk","3.0")
    from gi.repository import Gtk, Gdk, GLib
    GLib.set_prgname("PasteSink")
    window=Gtk.Window(title="Paste demo")
    window.set_default_size(384,248)
    window.move(38,420)
    box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12)
    box.set_border_width(14)
    box.pack_start(Gtk.Label(label="Image paste  ·  Local test"),False,False,0)
    text=Gtk.TextView()
    def paste(widget):
        img=Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_image()
        if img:
            print(f"accepted {img.get_width()}x{img.get_height()}",flush=True)
    text.connect("paste-clipboard",paste)
    text.get_buffer().set_text("等待粘贴图片")
    box.pack_start(text,True,True,0)
    window.add(box)
    window.show_all()
    text.grab_focus()
    Gtk.main()
