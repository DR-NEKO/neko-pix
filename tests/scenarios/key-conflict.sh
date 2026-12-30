# Use another X client to claim only the no-lock variant of two shortcuts.
# A conflict on one action must not disable capture or leave partial grabs.
window_id '^NekoPix$' >/dev/null
sleep .65
"$app" quit
wait "$pid"
cat >"$results/grab.py" <<'PY'
import ctypes as c
import sys
import time

X = c.CDLL("libX11.so.6")
X.XOpenDisplay.restype = c.c_void_p
d = c.c_void_p(X.XOpenDisplay(None))
X.XDefaultRootWindow.restype = c.c_ulong
root = c.c_ulong(X.XDefaultRootWindow(d))
for item in sys.argv[1:]:
    name, mods = item.split("/")
    key = X.XKeysymToKeycode(d, ord(name))
    assert key
    X.XGrabKey(d, key, int(mods), root, 0, 1, 1)
X.XSync(d, 0)
print("grabbed", flush=True)
if sys.argv[1] == "p/12":
    time.sleep(65)
PY
python3 "$results/grab.py" p/12 6/4 >"$results/guard.log" &
guard=$!
sleep .35
grep -q grabbed "$results/guard.log"
cfg="$XDG_CONFIG_HOME/neko-pix/settings.json"
mkdir -p "$(dirname "$cfg")"
printf '%s\n' '{"keys":["ctrl-1","ctrl-alt-p","ctrl-9"]}' >"$cfg"
cp "$cfg" "$results/original.json"
"$app" >>"$results/console.log" 2>&1 &
pid=$!
home=$(window_id '^NekoPix$')
sleep .8
import -window "$home" "$results/partial.png"
cmp "$cfg" "$results/original.json"
# Check another client can acquire Caps, Num and Caps+Num variants.
python3 "$results/grab.py" p/14 p/28 p/30
capture_key(){
    press "$1" .5
    window_id '^截图 · NekoPix$' >/dev/null
    press Escape .4
}
capture_key ctrl+1
xdotool key Caps_Lock Num_Lock
capture_key ctrl+1
xdotool key Caps_Lock Num_Lock
echo 'OK  partial startup, Ctrl+1 with Caps and Num, no leaked lock variants'
"$app" show
home=$(window_id '^NekoPix$')
sleep .55
edit_first(){
    xdotool mousemove --window "$home" 348 31 click 1 sleep .4
    xdotool key ctrl+a type "$1"
    press Return .55
}
edit_first Ctrl+6
import -window "$home" "$results/rejected.png"
cmp "$cfg" "$results/original.json"
python3 "$results/grab.py" 6/6 6/20 6/22
press Escape
capture_key ctrl+1
echo 'OK  conflicting edit rolls back before touching saved preferences'
"$app" show
home=$(window_id '^NekoPix$')
sleep .55
# Simulate a read-only settings directory and check the new grab is released.
chmod 500 "$(dirname "$cfg")"
edit_first Ctrl+8
chmod 700 "$(dirname "$cfg")"
cmp "$cfg" "$results/original.json"
python3 "$results/grab.py" 8/4 8/6 8/20 8/22
press Escape
capture_key ctrl+1
echo 'OK  write failure preserves the original grab and releases the staged key'
"$app" show
home=$(window_id '^NekoPix$')
sleep .55
edit_first Ctrl+8
grep -q '"ctrl-8"' "$cfg"
grep -q '"ctrl-9"' "$cfg"
grep -q '"ctrl-alt-p"' "$cfg"
python3 "$results/grab.py" 1/4 1/6 1/20 1/22
capture_key ctrl+8
kill "$guard"
echo 'OK  unrelated binding remains editable while pin is unavailable'
