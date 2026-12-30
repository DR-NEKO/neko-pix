window_id '^NekoPix$' >/dev/null
sleep 1
press Escape
"$app" record --setup --rect 270,85,692,290 --fps 24 --no-cursor
studio=$(window_id '^录屏工作台 · NekoPix$')
sleep .9
option(){ xdotool mousemove --window "$studio" "$1" "$2" sleep .16 click 1 sleep .45; }
option 308 76
import -window "$studio" "$results/defaults.png"
option 515 253
option 515 316
import -window "$studio" "$results/hints.png"
press Escape .65
xdotool mousemove 504 184
snapshot base
"$app" record --rect 270,85,692,290 --fps 24 --no-cursor --clicks --modifiers
window_id '^采集 · NekoPix$' >/dev/null
novis(){
    if xwininfo -root -tree|grep -F '"悬浮条 · NekoPix"' >/dev/null;then echo 'Launcher mapped before recording finished'; exit 1;fi
}
sleep 1.7
"$app" bar show
sleep .7
novis
xdotool mousemove 504 184 keydown ctrl keydown shift sleep .6 click 1 sleep .02
import -window root "$results/active.png"
xdotool sleep .3 keyup ctrl keyup shift sleep .65 mousemove 620 184 click 3 sleep .6 mousemove 750 184 click 2 sleep .7
xdotool mousemove 565 216 click 5 sleep .65
xdotool mousemove 506 184 key a b c sleep .25
import -window root "$results/text.png"
press F8 .8
novis
xdotool mousemove 504 184 keydown ctrl keydown shift sleep .25 click 1
import -window root "$results/paused.png"
xdotool keyup ctrl keyup shift
press F8 1.55
novis
xdotool mousemove 1150 650 keydown ctrl sleep .7
import -window root "$results/outside.png"
xdotool keyup ctrl mousemove 504 184 keydown ctrl keydown shift sleep .5 click 1
import -window root "$results/resumed.png"
xdotool keyup ctrl keyup shift sleep .95
press F9
wait_for_file mp4
window_id '^悬浮条 · NekoPix$' >/dev/null
for check in text paused outside;do
    compare -metric AE -extract 276x56+478+317 "$results/base.png" "$results/$check.png" null: 2>"$results/$check-diff"
done
ffmpeg -nostdin -v error -i "$folder"/*.mp4 -vf fps=12,scale=346:145 -pix_fmt rgb24 -f rawvideo - |python3 tests/probe-hints.py
echo 'OK  MP4 contained left, right, middle, wheel and modifier feedback on both sides of a pause'
echo 'OK  modifiers absent during pause, ordinary typing and outside the selection, launcher deferred'
