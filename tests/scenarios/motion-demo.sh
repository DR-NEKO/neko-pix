window_id '^NekoPix$' >/dev/null
sleep 1
"$app" record --rect 268,329,926,300 --fps 12 --no-cursor
bar=$(window_id '^采集 · NekoPix$')
xdotool sleep 1.3 mousemove 670 522
for _ in {1..6};do xdotool click 5 sleep .17;done
sleep .6
press F9
wait_for_file mp4
xdotool mousemove --window "$bar" 315 27 click 1
wait_for_file gif
gif=("$folder"/*.gif)
test -s "${gif[0]}"
press Escape .6
"$app" pin "${gif[0]}"
pin=$(window_id '^贴图 · NekoPix$')
xdotool mousemove --window "$pin" 230 117 sleep 1.4
press Home
copy_png first
press Left .65
press Up
press Up
xdotool mousemove --window "$pin" 248 168 sleep .4
import -window "$pin" "$results/motion.png"
printf 'wait'|xclip -selection clipboard -i >"$results/wait.log" 2>&1
copy_png last
[[ $(image_size "$results/last.png") == 926x300 ]]
if compare -metric AE "$results/first.png" "$results/last.png" null: 2>"$results/diff";then exit 1;fi
echo "OK  direct recording to GIF and independent first and final frame copies"
