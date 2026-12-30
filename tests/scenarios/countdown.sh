window_id '^NekoPix$' >/dev/null
sleep 1
"$app" capture --delay 3
bar=$(window_id '^定时截图 · NekoPix$')
sleep .5
snapshot countdown
press ctrl+1
sleep .5
if xwininfo -root -tree |grep -q '定时截图 ·'; then exit 1; fi
"$app" capture --delay 60 --screen
bar=$(window_id '^定时截图 · NekoPix$')
sleep .42
xdotool mousemove --window "$bar" 235 23 click 1
window_id '^截图 · NekoPix$' >/dev/null
sleep .8
copy_png immediate
"$app" capture --delay 1 --screen
window_id '^截图 · NekoPix$' >/dev/null
sleep .7
copy_png timed
compare -metric AE "$results/timed.png" "$results/immediate.png" null: 2>"$results/diff.txt"
"$app" capture --delay 2
window_id '^定时截图 · NekoPix$' >/dev/null
"$app" cancel
sleep 2.3
if xwininfo -root -tree |grep -E -q '(定时)?截图 ·'; then exit 1; fi
echo "OK  countdown cancel via global hotkey and IPC, capture now, no timer in pixels"
