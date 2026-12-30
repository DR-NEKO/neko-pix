# Oversized lossless PNGs must survive INCR, including alpha and hidden RGB.
# Use deterministic noise larger than Xvfb's default 16 MiB BIG-REQUESTS.
window_id '^NekoPix$' >/dev/null
sleep .8
press Escape .5
python3 - "$results" <<'PY'
import random
import sys
from pathlib import Path
data = random.Random(94).randbytes(2304 * 1920 * 4)
(Path(sys.argv[1]) / "noise.rgba").write_bytes(data)
PY
convert -size 2304x1920 -depth 8 "rgba:$results/noise.rgba" -define png:compression-level=0 "PNG32:$results/noise.png"
printf reset | xclip -selection clipboard -i >"$results/reset.log" 2>&1
"$app" run --do copy --file "$results/noise.png"
for _ in {1..100};do
    if timeout 8 xclip -selection clipboard -o -t TARGETS 2>/dev/null | grep -qx 'image/png'; then break;fi
    sleep .15
done
fetch(){
    timeout 12 xclip -selection clipboard -o -t image/png >"$results/$1.png"
    (( $(stat -c %s "$results/$1.png") > 16777216 ))
}
# Eight stalled readers must not keep the sender occupied indefinitely.
python3 - <<'PY'
import ctypes as C
import subprocess
import time
lib = C.CDLL("libX11.so.6")
P, U, I = C.c_void_p, C.c_ulong, C.c_int
def call(name, result, *args):
    f = getattr(lib, name)
    f.argtypes, f.restype = args, result
    return f
d = call("XOpenDisplay", P, C.c_char_p)(None)
assert d
root = call("XDefaultRootWindow", U, P)(d)
win = call("XCreateSimpleWindow", U, P, U, I, I, I, I, I, U, U)(d, root, 0, 0, 1, 1, 0, 0, 0)
atom = lambda name: call("XInternAtom", U, P, C.c_char_p, I)(d, name.encode(), 0)
convert = call("XConvertSelection", I, P, U, U, U, U, U)
for n in range(8):
    convert(d, atom("CLIPBOARD"), atom("image/png"), atom(f"STALLED{n}"), win, 0)
call("XSync", I, P, I)(d, 0)
time.sleep(.3)
props = subprocess.check_output(["xprop", "-id", str(win)])
assert props.count(b"(INCR)") == 8, props
time.sleep(4.1)
PY
fetch first &
reader=$!
fetch second
wait "$reader"
cmp "$results/first.png" "$results/second.png"
convert "$results/first.png" -depth 8 rgba:- | cmp - "$results/noise.rgba"
echo 'OK  two external X11 INCR readers, exact RGBA including transparent pixels'
"$app" pin
window_id '^贴图 · NekoPix$' >/dev/null
press Escape .5
printf replacement | xclip -selection clipboard -i >"$results/replaced.log" 2>&1
[[ $(xclip -selection clipboard -o) == replacement ]]
echo 'OK  local re-pin and clipboard replacement'
