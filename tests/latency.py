"""Measure Ctrl+1 → visible candidate and Ctrl+C → X11 owner, PNG reader and unmap.
Run only from tests/smoke-x11.sh, never against the user's session.
"""
import ctypes as c
import json
import math
import os
from pathlib import Path
import statistics
import struct
import subprocess
import sys
import time
import tempfile

pid, directory = sys.argv[1:]
out = Path(directory)
assert out / "home" == Path.home() and out.name.startswith("x11.")
P, I, U, S = c.c_void_p, c.c_int, c.c_ulong, c.c_char_p
X, Xt = c.CDLL("libX11.so.6"), c.CDLL("libXtst.so.6")


def bind(lib, name, result, *args):
    f = getattr(lib, name)
    f.argtypes, f.restype = args, result
    return f


d = bind(X, "XOpenDisplay", P, S)(None)
root = bind(X, "XDefaultRootWindow", U, P)(d)
screen = bind(X, "XDefaultScreen", I, P)(d)
width = bind(X, "XDisplayWidth", I, P, I)(d, screen)
height = bind(X, "XDisplayHeight", I, P, I)(d, screen)
flush = bind(X, "XFlush", I, P)
sync = bind(X, "XSync", I, P, I)
get = bind(X, "XGetImage", P, P, U, I, I, I, I, U, I)
pixel = bind(X, "XGetPixel", U, P, I, I)
destroy = bind(X, "XDestroyImage", I, P)
fake = bind(Xt, "XTestFakeKeyEvent", I, P, I, I, U)
code = bind(X, "XKeysymToKeycode", c.c_ubyte, P, U)
key = lambda name: code(d, bind(X, "XStringToKeysym", U, S)(name.encode()))
legacy = bool(os.getenv("NPIX_BENCH_LEGACY"))
ctrl, alt, one, copy = map(key, ("Control_L", "Alt_L", "a" if legacy else "1", "c"))
x, y, w, h = (width - 658) // 2, (height - 372) // 2, 658, 372
drag = bool(os.getenv("NPIX_BENCH_DRAG"))
if drag:
    assert width >= 1280 and height >= 800
    motion = bind(Xt, "XTestFakeMotionEvent", I, P, I, I, I, U)
    button = bind(Xt, "XTestFakeButtonEvent", I, P, I, I, U)
    x, y, w, h = 32, 32, width - 64, height - 64
elif os.getenv("NPIX_BENCH_LARGE"):
    x, y, w, h = 64, 64, width - 128, height - 128
selection = bind(X, "XInternAtom", U, P, S, I)(d, b"CLIPBOARD", 0)
owner = bind(X, "XGetSelectionOwner", U, P, U)
background = 0x28508F
# A borderless override-redirect client is independent of WM titlebar themes.
win = bind(X, "XCreateSimpleWindow", U, P, U, I, I, I, I, I, U, U)(
    d, root, x, y, w, h, 0, 0, background)
props = (U * 16)()
# offsetof(XSetWindowAttributes, override_redirect) in a 64-bit Xlib.
assert c.sizeof(U) == 8
props[11] = 1
bind(X, "XChangeWindowAttributes", I, P, U, U, P)(d, win, 1 << 9, props)
bind(X, "XMapRaised", I, P, U)(d, win)
bind(X, "XWarpPointer", I, P, U, U, I, I, I, I, I, I)(
    d, 0, root, 0, 0, 0, 0, x + 220, y + 110)
sync(d, 0)


def samples():
    image = get(d, root, x - 1, y + 73, 10, 1, ~0, 2)
    assert image
    result = tuple(pixel(image, col, 0) & 0xffffff for col in (0,1,9))
    destroy(image)
    return result


def stroke(k):
    combo = [ctrl, alt, one] if legacy and k == one else [ctrl, k]
    start = time.monotonic_ns()
    for val in combo:
        fake(d, val, 1, 0)
    for val in reversed(combo):
        fake(d, val, 0, 0)
    flush(d)
    return start


def until(start, check):
    while True:
        now = samples()
        elapsed = (time.monotonic_ns() - start) / 1e6
        if check(now):
            return round(elapsed, 2)
        if elapsed > 5000:
            raise RuntimeError(f"no transition, pixels {list(map(hex, now))}")
        time.sleep(.0015)


def stat():
    fields = (Path("/proc") / pid / "stat").read_text().split(") ", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def mem():
    data = (Path("/proc") / pid / "status").read_text().splitlines()
    return {ln.split(":")[0]: round(int(ln.split()[1]) / 1024, 1) for ln in data
            if ln.startswith(("VmRSS:", "VmHWM:", "RssAnon:"))}


def summary(values):
    return {k: v for k, v in (
        ("median", round(statistics.median(values), 2)),
        ("p95", sorted(values)[math.ceil(.95 * len(values)) - 1]), ("max", max(values)))}


idle = float(os.environ.get("NPIX_BENCH_IDLE", "0"))
time.sleep(.55 + idle)
before = samples()
print(f"{width}x{height} sample {list(map(hex, before))}", flush=True)
assert before[1] == background
count = int(os.getenv("NPIX_BENCH_N", "20"))
assert 2 <= count <= 100
bench = {"screen": [width, height], "cycles": count, "before_MiB": mem()}
fd_dir = Path("/proc") / pid / "fd"
bench["fds_before"] = len(list(fd_dir.iterdir()))
visible, closed, ownership, read = [], [], [], []
if drag:
    # First measure the full candidate, then drag an inset manual crop.
    # Each source pixel is inside the solid window so we can verify RGBA.
    w, h = w - 64, h - 64
    bench["manual_drag"] = True
bench["selection"] = [w, h]
bench["extra_idle_s"] = idle
bench["pause_before_copy_s"] = float(os.getenv("NPIX_BENCH_PAUSE", 0))
for i in range(count + 1):
    # A stale selection cannot satisfy the clipboard assertion.
    subprocess.run(["xclip", "-selection", "clipboard", "-i"], input=b"reset",
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
    shown = until(stroke(one), lambda rgb: 0x2ED6B9 in rgb[:2] and rgb[2] == background)
    if i == 0:
        bench["first_ms"] = shown
        bench["open_MiB"] = mem()
    else:
        visible.append(shown)
    if drag:
        motion(d, screen, x + 32, y + 32, 0)
        button(d, 1, 1, 35)
        motion(d, screen, x + 32 + w, y + 32 + h, 65)
        button(d, 1, 0, 40)
        sync(d, 0)
    if pause := float(os.getenv("NPIX_BENCH_PAUSE", 0)):
        time.sleep(pause)
    previous = owner(d, selection)
    sink = tempfile.TemporaryFile()
    start = stroke(copy)
    gone = ready = reader = fetched = None
    while gone is None or fetched is None:
        if ready is None and owner(d, selection) not in (0, previous):
            ready = round((time.monotonic_ns() - start) / 1e6, 2)
            reader = subprocess.Popen(["xclip", "-selection", "clipboard", "-o", "-t", "image/png"],
                                      stdout=sink)
        if fetched is None and reader and reader.poll() is not None:
            fetched = round((time.monotonic_ns() - start) / 1e6, 2)
        if gone is None and samples() == before:
            gone = round((time.monotonic_ns() - start) / 1e6, 2)
        assert time.monotonic_ns() - start < 5e9, "clipboard not updated"
        time.sleep(.0015 if ready is None else .0005)
    assert reader.returncode == 0
    sink.seek(0)
    data = sink.read()
    sink.close()
    if i:
        closed.append(gone)
        ownership.append(ready)
        read.append(fetched)
    else:
        bench["first_read_ms"] = fetched
    assert data[:8] == b"\x89PNG\r\n\x1a\n" and struct.unpack(">II", data[16:24]) == (w, h)
    if i == 0:
        (out / "candidate.png").write_bytes(data)
        reference = data
    else:
        assert data == reference, f"stale or changed frame in cycle {i}"
    print(f"cycle {i:2}: {shown} ms, close {gone} ms", flush=True)
    time.sleep(.035)
# Verify all source pixels outside the measurement loop.
pixels = subprocess.check_output(["convert", str(out / "candidate.png"), "-depth", "8", "rgba:-"])
assert pixels == bytes([40, 80, 143, 255]) * (w * h)
bench.update({"copy_owner_ms": summary(ownership), "copy_read_ms": summary(read), "visible_ms": summary(visible), "close_ms": summary(closed), "after_MiB": mem()})
time.sleep(.55 + idle)
begin = stat()
time.sleep(1)
bench["idle_cpu_one_core_pct"] = round(100 * (stat() - begin), 1)
bench["idle_MiB"] = mem()
bench["fds_idle"] = len(list(fd_dir.iterdir()))
print(json.dumps(bench), flush=True)
(out / "latency.json").write_text(json.dumps(bench, indent=2) + "\n")
