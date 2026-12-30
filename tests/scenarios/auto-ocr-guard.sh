# Isolated OCR observer. Use the installed Tesseract for actual recognition.
# The observer only records worker PIDs, never the image or its text.
window_id '^NekoPix$' >/dev/null
sleep .6
export TEST_ENGINE=$(command -v tesseract)
mkdir -p "$results/engine" "$XDG_CONFIG_HOME/neko-pix"
export PATH="$results/engine:$PATH"
cat >"$results/engine/tesseract" <<'PY'
#!/usr/bin/env python3
import fcntl, os, pathlib, sys, time
base = pathlib.Path(os.environ["results"])
if "stdin" in sys.argv:
    lock = (base / "ocr.lock").open("a")
    os.set_inheritable(lock.fileno(), True)
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        (base / "overlap").touch()
    with (base / "workers").open("a") as out:
        print(os.getpid(), file=out)
    while (base / "hold").exists():
        time.sleep(.035)
    if (base / "fail").exists():
        sys.exit(1)
os.execv(os.environ["TEST_ENGINE"], [os.environ["TEST_ENGINE"], *sys.argv[1:]])
PY
chmod +x "$results/engine/tesseract"
touch "$results/workers"
restart_for_ocr(){
    "$app" quit
    wait "$pid"
    printf '{"auto_pin_ocr":%s,"auto_qr":false}\n' "$1" >"$XDG_CONFIG_HOME/neko-pix/options.json"
    "$app" >>"$results/console.log" 2>&1 &
    pid=$!
    window_id '^NekoPix$' >/dev/null
    sleep .75
}
calls(){ wc -l <"$results/workers"; }
wait_calls(){
    for _ in {1..80}; do
        if (( $(calls) >= $1 )); then return; fi
        sleep .15
    done
    echo "Expected $1 OCR calls, got $(calls)"
    return 1
}
wait_exit(){
    for _ in {1..80}; do
        if ! kill -0 "$1" 2>/dev/null; then sleep .25; return; fi
        sleep .1
    done
    echo "OCR worker $1 did not stop"
    return 1
}
pin_fixture(){
    "$app" capture --rect 262,74,498,146 "$@"
    window_id '^截图 · NekoPix$' >/dev/null
    sleep .65
    xdotool key 2
    pin=$(window_id '^贴图 · NekoPix$')
    xdotool mousemove 23 77
}
restart_for_ocr false
pin_fixture
sleep 1.3
[[ $(calls) == 0 ]]
press Escape .45
restart_for_ocr true
pin_fixture --private
sleep 1.3
[[ $(calls) == 0 ]]
press Escape .45
convert -delay 25 -size 285x130 xc:red xc:blue -loop 0 "$results/animation.gif"
"$app" pin "$results/animation.gif"
anim=$(window_id '^贴图 · NekoPix$')
sleep 1.25
[[ $(calls) == 0 ]]
xdotool windowactivate "$anim" key Escape sleep .45
shot 262,74,498,146
press alt+w .65
feed=$(window_id '^窗口贴图 · NekoPix$')
sleep 1.25
[[ $(calls) == 0 ]]
xdotool windowactivate "$feed" key Escape sleep .45
echo 'OK  opt-out, private, animated and live pins never launch background OCR'

pin_fixture
wait_calls 1
wait_exit "$(tail -1 "$results/workers")"
touch "$results/fail"
press y .12
press ctrl+a .12
press ctrl+c
wait_text cached 'Edge Station 2048'
[[ $(calls) == 1 ]]
press ctrl+h .4
wait_calls 2
wait_exit "$(tail -1 "$results/workers")"
xdotool mousemove 15 35 sleep .2 mousemove --window "$pin" 16 34 sleep .35
copy_png highlighted
[[ $(image_size "$results/highlighted.png") == 498x146 ]]
[[ $(calls) == 2 ]]
press Escape .45
echo 'OK  Y reuses the map, a new annotation invalidates it, failure stays quiet'

touch "$results/hold"
pin_fixture
"$app" toggle
sleep 1.25
[[ $(calls) == 2 ]]
"$app" toggle
wait_calls 3
worker=$(tail -1 "$results/workers")
"$app" pin "$results/highlighted.png"
sleep 1.3
[[ $(calls) == 3 && ! -e "$results/overlap" ]]
# The foreground hotkey must still work while the only OCR slot is busy.
xdotool key ctrl+1
window_id '^截图 · NekoPix$' >/dev/null
press Escape .4
"$app" toggle
wait_exit "$worker"
sleep .6
[[ $(calls) == 3 && ! -e "$results/overlap" ]]
"$app" toggle
wait_calls 4
worker=$(tail -1 "$results/workers")
xdotool windowactivate "$pin" key Escape sleep .28
# The first visible window on restore is not guaranteed to be the worker's
# owner. Close the remaining pin, too, before checking for orphan processes.
if other=$(xwininfo -root -tree | awk -F'"' '$2 == "贴图 · NekoPix" {print $1}' | head -1) && [[ -n $other ]]; then
    xdotool windowactivate "$other" key Escape sleep .45
fi
wait_exit "$worker"
[[ ! -e "$results/overlap" ]]
echo 'OK  hiding cancels active and queued workers, only one worker runs, closing also cancels'
