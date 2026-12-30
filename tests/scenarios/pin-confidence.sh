# Mix two recognizer scores on the same line. Force known word boxes on a
# blank image so this checks real pointer routing independent of OCR models.
window_id '^NekoPix$' >/dev/null
sleep .6
"$app" quit
wait "$pid"
export TEST_ENGINE=$(command -v tesseract)
mkdir -p "$results/engine"
cat >"$results/engine/tesseract" <<'PY'
#!/usr/bin/env python3
import os, pathlib, sys
if "stdin" not in sys.argv:
    os.execv(os.environ["TEST_ENGINE"], [os.environ["TEST_ENGINE"], *sys.argv[1:]])
sys.stdin.buffer.read()
print("level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext")
print("5\t1\t1\t1\t1\t1\t50\t90\t100\t60\t4.1\tnoise")
print("5\t1\t1\t1\t1\t2\t250\t90\t180\t60\t96.8\tcorrect")
pathlib.Path(os.environ["results"], "recognized").touch()
PY
chmod +x "$results/engine/tesseract"
export PATH="$results/engine:$PATH"
"$app" >>"$results/console.log" 2>&1 &
pid=$!
window_id '^NekoPix$' >/dev/null
sleep .85
press Escape .55
convert -size 400x160 xc:white "$results/blank.png"
"$app" pin "$results/blank.png"
pin=$(window_id '^贴图 · NekoPix$')
for _ in {1..60};do [[ -f "$results/recognized" ]] && break; sleep .2;done
[[ -f "$results/recognized" ]]
sleep .5
origin(){
    xwininfo -id "$pin" |awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x,$4}'
}
read -r x y < <(origin)
xdotool mousemove --window "$pin" "$((pin_margin+35))" "$((pin_margin+50))" mousedown 1 sleep .1 mousemove_relative -- 44 30 sleep .15 mouseup 1 sleep .35
read -r nx ny < <(origin)
(( nx==x+44 && ny==y+30 ))
copy_png after-low
compare -metric AE "$results/blank.png" "$results/after-low.png" null: 2>"$results/low.diff"
echo 'OK  drag over 4.1-confidence noise moves the image and Ctrl+C copies PNG'
xdotool mousemove --window "$pin" "$((pin_margin+122))" "$((pin_margin+50))" mousedown 1 sleep .1 mousemove --window "$pin" "$((pin_margin+211))" "$((pin_margin+50))" sleep .14 mouseup 1 sleep .3
press ctrl+c
wait_text exact 'correct'
press ctrl+a
press ctrl+c
wait_text all 'correct'
[[ $(cat "$results/all.txt") == correct ]]
echo 'OK  neighboring high-confidence text remains selectable and Ctrl+A omits noise'
