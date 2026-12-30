window_id '^NekoPix$' >/dev/null
sleep 1
shot 262,74,498,146
press 2 .65
pin=$(window_id '^贴图 · NekoPix$')
xdotool mousemove 42 88
copy_png source
press y .09
pin_shot(){ import -window "$pin" "$results/$1.png"; }
pin_shot ready
xdotool mousemove --window "$pin" 15 34 mousedown 1 sleep .15 mousemove --window "$pin" 323 35 sleep .2 mouseup 1 sleep .36
pin_shot selection
press ctrl+c
wait_text line "Edge Station 2048"
grep -q 'Edge Station 2048' "$results/line.txt"
press r .6
pin_shot rotated
xdotool mousemove --window "$pin" 69 24 click --repeat 2 --delay 90 1 sleep .4
pin_shot rotated-selected
press ctrl+c
xclip -o -selection clipboard -t UTF8_STRING >"$results/second.txt"
tr -d ' ' <"$results/second.txt"|grep -q '设备性能概览'
press shift+r .55
press ctrl+u .5
copy_png underline
diff=$(compare -metric AE "$results/source.png" "$results/underline.png" null: 2>&1 || true)
((diff>100))
press space .75
window_id '^截图 · NekoPix$' >/dev/null
press ctrl+z .4
press Return .75
copy_png undone
compare -metric AE "$results/source.png" "$results/undone.png" null: 2>"$results/diff.txt"
# Remove the previous image target so a deferred highlight cannot
# accidentally pass or fail against the stale, unmarked clipboard bitmap.
printf 'waiting' | xclip -selection clipboard -i >"$results/waiting.log" 2>&1
press y .08
press ctrl+a .1
press ctrl+h .1
copy_png highlight
diff=$(compare -metric AE "$results/source.png" "$results/highlight.png" null: 2>&1 || true)
((diff>2000))
echo 'OK  inline OCR drag, rotated line, underline, re-edit, undo, highlight'
