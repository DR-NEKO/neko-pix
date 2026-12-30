"""Exercise the public hotkeys on the isolated desktop of smoke-x11.sh."""
import ctypes as c
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import time

pid, directory = sys.argv[1:]
out = Path(directory)
if out / "home" != Path.home() or not out.name.startswith("x11.") or not __debug__:
    raise SystemExit("Use tests/smoke-x11.sh <binary> stress with assertions enabled")
proc = Path("/proc") / pid
P, I, U, S, W = c.c_void_p, c.c_int, c.c_ulong, c.c_char_p, c.c_uint32
X, Xt, Res = map(c.CDLL, ("libX11.so.6", "libXtst.so.6", "libxcb-res.so.0"))


def bind(lib, name, result, *args):
    f = getattr(lib, name)
    f.argtypes, f.restype = args, result
    return f


d = bind(X, "XOpenDisplay", P, S)(None)
assert d and c.sizeof(U) == 8
root = bind(X, "XDefaultRootWindow", U, P)(d)
xcb = bind(c.CDLL("libxcb.so.1"), "xcb_connect", P, S, P)(None, None)
free = bind(c.CDLL(None), "free", None, P)


def query(name, *args):
    # XCB's cookie is a single unsigned sequence number.
    method = "xcb_res_query_client_" + name
    params = (W, P) if name == "ids" else (W,)
    cookie = bind(Res, method, W, P, *params)(xcb, *args)
    reply = bind(Res, method + "_reply", P, P, W, P)(xcb, cookie, None)
    assert reply, "X-Resource 1.2 is required on the test server"
    try:
        size = 32 + c.c_uint32.from_address(reply + 4).value * 4
        return c.string_at(reply, size)
    finally:
        free(reply)


def resources():
    # One process may have separate GPUI, clipboard, hotkey and capture clients.
    ids = query("ids", 1, (W * 2)(0, 2))
    offset = 32
    clients = []
    while offset < len(ids):
        xid, mask, size = struct.unpack_from("=III", ids, offset)
        offset += 12
        if mask == 2 and size == 4 and struct.unpack_from("=I", ids, offset)[0] == int(pid):
            clients.append(xid)
        offset += size
    assert clients, "X-Resource could not identify the local application"
    names = bind(X, "XGetAtomName", P, P, U)
    xfree = bind(X, "XFree", I, P)
    types = {}
    pixmaps = 0
    for xid in clients:
        for atom, n in struct.iter_unpack("=II", query("resources", xid)[32:]):
            ptr = names(d, atom)
            name = c.string_at(ptr).decode()
            xfree(ptr)
            types[name] = types.get(name, 0) + n
        pixmaps += struct.unpack_from("=Q", query("pixmap_bytes", xid), 8)[0]
    return dict(x_clients=len(clients), x_resources=sum(types.values()), x_pixmap_bytes=pixmaps, x_types=types)


def sample(n):
    snapshot = dict(cycle=n, fds=len(list((proc / "fd").iterdir())), **resources())
    for line in (proc / "status").read_text().splitlines():
        if line.startswith(("VmRSS:", "VmHWM:", "RssAnon:")):
            snapshot[line.split(":")[0] + "_MiB"] = round(int(line.split()[1]) / 1024, 1)
    print(json.dumps(snapshot), flush=True)
    return snapshot


sync = bind(X, "XSync", I, P, I)
get = bind(X, "XGetImage", P, P, U, I, I, I, I, U, I)
pixel = bind(X, "XGetPixel", U, P, I, I)
destroy = bind(X, "XDestroyImage", I, P)
fake = bind(Xt, "XTestFakeKeyEvent", I, P, I, I, U)
code = bind(X, "XKeysymToKeycode", c.c_ubyte, P, U)
symbol = bind(X, "XStringToKeysym", U, S)
ctrl, one, two, copy, esc = [code(d, symbol(k)) for k in (b"Control_L", b"1", b"2", b"c", b"Escape")]
set_bg = bind(X, "XSetWindowBackground", I, P, U, U)
clear = bind(X, "XClearWindow", I, P, U)
selection = bind(X, "XInternAtom", U, P, S, I)(d, b"CLIPBOARD", 0)
set_owner = bind(X, "XSetSelectionOwner", I, P, U, U, U)
owner = bind(X, "XGetSelectionOwner", U, P, U)
focus = bind(X, "XGetInputFocus", I, P, P, P)
x, y, w, h = 100, 100, 480, 280
win = bind(X, "XCreateSimpleWindow", U, P, U, I, I, I, I, I, U, U)(
    d, root, x, y, w, h, 0, 0, 0)
props = (U * 16)()
props[11] = 1  # XSetWindowAttributes.override_redirect on 64-bit Linux.
bind(X, "XChangeWindowAttributes", I, P, U, U, P)(d, win, 1 << 9, props)
bind(X, "XMapRaised", I, P, U)(d, win)
bind(X, "XWarpPointer", I, P, U, U, I, I, I, I, I, I)(d, 0, root, 0, 0, 0, 0, 310, 250)


def stroke(*keys):
    for key in keys:
        fake(d, key, 1, 0)
    for key in reversed(keys):
        fake(d, key, 0, 0)
    sync(d, 0)


def until(condition, name):
    end = time.monotonic() + 6
    while not condition():
        if time.monotonic() > end:
            raise RuntimeError(f"Cycle {n}: timeout waiting for {name}")
        time.sleep(.004)


def ready():
    img = get(d, root, x, y + 45, 11, 1, ~0, 2)
    assert img
    result = pixel(img, 0, 0) & 0xffffff == 0x2ed6b9 and pixel(img, 10, 0) & 0xffffff == color
    destroy(img)
    return result


def pin_focused():
    target = U()
    focus(d, c.byref(target), c.byref(I()))
    return f'0x{target.value:x} "贴图 · NekoPix"' in (tree() or "")


def tree():
    # Openbox may destroy a frame mid-query. Retry via until().
    result = subprocess.run(["xwininfo", "-root", "-tree"], timeout=3, capture_output=True)
    return result.stdout.decode() if result.returncode == 0 else None


def closed():
    windows = tree()
    return windows and '"截图 · NekoPix"' not in windows and '"贴图 · NekoPix"' not in windows


count = int(os.getenv("NPIX_STRESS_N", "200"))
assert 4 <= count <= 5000
reference = {}
samples = [sample(0)]
start = time.monotonic()
for n in range(1, count + 1):
    # Three colors cycle independently of the direct/pin alternation.
    color = (0x28508F, 0xAC3B21, 0x50863A)[n % 3]
    set_bg(d, win, color)
    clear(d, win)
    set_owner(d, selection, 0, 0)
    sync(d, 0)
    assert owner(d, selection) == 0
    stroke(ctrl, one)
    until(ready, "candidate border and current pixels")
    if n % 2 == 0:
        stroke(two)
        until(pin_focused, "focused pin")
    stroke(ctrl, copy)
    until(lambda: owner(d, selection), "clipboard")
    png = subprocess.check_output(["xclip", "-selection", "clipboard", "-o", "-t", "image/png"], timeout=5)
    if n % 2 == 0:
        stroke(esc)
    until(closed, "editor and pin teardown")
    if color not in reference:
        assert struct.unpack(">II", png[16:24]) == (w, h)
        rgba = subprocess.check_output(["convert", "png:-", "-depth", "8", "rgba:-"], input=png)
        assert rgba == (color.to_bytes(3, "big") + b"\xff") * (w * h)
        reference[color] = png
    assert png == reference[color], f"Cycle {n}: changed/stale output"
    if n % 20 == 0 or n == count:
        time.sleep(.85)
        samples.append(sample(n))
    else:
        time.sleep(.015)

summary = dict(cycles=count, pins=count // 2, seconds=round(time.monotonic() - start, 2), samples=samples)
(out / "stress.json").write_text(json.dumps(summary, indent=2) + "\n")
# A cursor can be cached on first use, but window-owned resources must go
# away on close. Write the full trend even when the regression is present.
for name in ("WINDOW", "COLORMAP", "SyncCounter"):
    counts = [s["x_types"].get(name, 0) for s in samples]
    assert max(counts) == counts[0], f"X11 {name} retained after teardown: {counts}"
for name in ("x_clients", "x_resources", "fds"):
    counts = [s[name] for s in samples[1:]]
    assert counts[-1] <= counts[0] + 2, f"{name} grew after warmup: {counts}"
print(f"OK  {count} pixel-verified copies, {count//2} pin/close cycles in {summary['seconds']} s")
