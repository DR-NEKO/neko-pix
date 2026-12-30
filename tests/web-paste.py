"""A local, ephemeral WebKitGTK editing surface for the X11 smoke desktop."""
import json
import os
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
try:
    gi.require_version("WebKit2", "4.1")
except ValueError:
    gi.require_version("WebKit2", "4.0")
from gi.repository import GLib, Gtk, WebKit2

out = Path(os.environ["results"])
assert os.environ["HOME"] == str(out / "home")
# No clipboard API or paste override. Observe WebKit's ordinary contenteditable
# insertion and report where its own image was laid out for a pixel comparison.
html = """<!doctype html>
<html lang="zh-CN"><head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy"
 content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data: blob: webkit-fake-url:; connect-src 'none'">
<style>
*{box-sizing:border-box}
body{margin:0;background:#f6f8fa;color:#1b3547;font:15px 'DejaVu Sans',sans-serif}
header{background:#163043;color:white;height:56px;padding:16px 32px;font-size:18px;font-weight:600}
header span{float:right;font-size:14px;font-weight:400;color:#bce6df}
main{padding:22px 32px}
h1{font-size:22px;margin:0 0 7px}
p{margin:0 0 20px;color:#607889}
#editor{padding:22px;min-height:238px;border:1px solid #c4d7d9;border-radius:10px;
 background:white;line-height:24px;caret-color:transparent;outline:none}
#editor:focus{border-color:#047e74}
#editor:empty:before{content:'在这里粘贴一张截图';color:#657d8b}
img{display:block}
</style></head>
<body>
<header>Fieldnote <span>WebKitGTK · 本地编辑</span></header>
<main><h1>设备运行记录</h1><p>台架 07　/　仪表盘快照</p>
<div id="editor" contenteditable="true" spellcheck="false"></div></main>
<script>
const editor = document.querySelector("#editor");
const send = (event) => window.webkit.messageHandlers.observe.postMessage(JSON.stringify(event));
let pasted = false, seen = false;
editor.addEventListener("paste", event => {
  pasted = event.isTrusted;
  send({event:"paste", trusted:pasted, types:Array.from(event.clipboardData.types)});
});
function inspect() {
  const images = editor.querySelectorAll("img");
  if (seen || !pasted || images.length !== 1 || !images[0].naturalWidth) return;
  const img = images[0], box = img.getBoundingClientRect();
  if (!box.width || !box.height) return;
  seen = true;
  send({event:"image", count:images.length, width:img.naturalWidth,
        height:img.naturalHeight, x:Math.round(box.left), y:Math.round(box.top),
        w:box.width, h:box.height, scale:window.devicePixelRatio});
}
editor.focus();
send({event:"ready", images:editor.querySelectorAll("img").length});
setInterval(inspect, 80);
</script></body></html>"""


def message(_manager, result):
    value = result.get_js_value() if hasattr(result, "get_js_value") else result
    detail = json.loads(value.to_string())
    print(json.dumps(detail), flush=True)
    if detail["event"] == "ready" and detail["images"] == 0:
        (out / "web-ready").touch()
    if detail["event"] == "image":
        assert detail["scale"] == 1 and detail["count"] == 1
        assert detail["w"] == detail["width"] and detail["h"] == detail["height"]
        coords = ("x", "y", "width", "height")
        (out / "web-image").write_text(" ".join(str(detail[k]) for k in coords) + "\n")


print("WebKitGTK", WebKit2.get_major_version(), WebKit2.get_minor_version(), flush=True)
window = Gtk.Window(title="WebKit image paste")
manager = WebKit2.UserContentManager()
manager.connect("script-message-received::observe", message)
assert manager.register_script_message_handler("observe")
view = WebKit2.WebView(
    web_context=WebKit2.WebContext.new_ephemeral(), user_content_manager=manager
)
window.set_decorated(False)
window.set_default_size(778, 444)
window.move(251, 178)
window.add(view)
window.connect("destroy", Gtk.main_quit)
window.show_all()
view.grab_focus()
view.load_html(html, None)
GLib.timeout_add_seconds(45, Gtk.main_quit)
Gtk.main()
