home=$(window_id '^NekoPix$')
sleep 1.2
import -window "$home" "$results/home.png"
press ctrl+b .9
bar=$(window_id '^悬浮条 · NekoPix$')
snap(){ sleep .32; import -window "$bar" "$results/$1.png"; }
visible(){ xwininfo -id "$bar" |grep -q "Map State: $1"; }
geometry(){ xwininfo -id "$bar"|awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{y=$4} /Width:/{w=$2} /Height:/{print x,y,w,$2}'; }
snap open
read -r x y w h < <(geometry)
echo "Palette $x $y $w $h"
[[ $w -gt 300 && $h == 46 ]]
xdotool mousemove --window "$bar" 10 24 mousedown 1 sleep .15 mousemove 342 182 sleep .4 mouseup 1 sleep .5
read -r x y w h < <(geometry)
echo "Moved $x $y $w $h"
(( x>322&&x<342&&y>148&&y<166 ))
snapshot position
xdotool mousemove --window "$bar" 48 24 click 3 sleep .6
snap folded
read -r x y w h < <(geometry)
[[ "$w" == 86 ]]
xdotool mousemove --window "$bar" 75 24 click 1 sleep .6
snap expanded
read -r x y w h < <(geometry)
[[ $w -gt 300 ]]
xdotool mousemove --window "$bar" 58 24 click 1
select_area 270 85 962 375
visible IsUnMapped
snapshot hidden
press ctrl+c .8
visible IsViewable
timeout 6 xclip -o -selection clipboard -t image/png >"$results/clean.png"
[[ $(image_size "$results/clean.png") == 692x290 ]]
"$app" bar hide
sleep .65
xdotool mousemove 64 65
import -window root "$results/desktop.png"
convert "$results/desktop.png" -crop 692x290+270+85 +repage "$results/ref.png"
compare -metric AE "$results/clean.png" "$results/ref.png" null: 2>"$results/ae"
"$app" bar show
bar=$(window_id '^悬浮条 · NekoPix$')
sleep .65
read -r x2 y2 w h < <(geometry)
[[ $x2 == "$x" && $y2 == "$y" ]]
echo 'OK  non-activating bar, drag, fold, recover, click to capture, exact pixels and position memory'
"$app" bar settings
settings=$(window_id '^偏好设置 · NekoPix$')
sleep .7
import -window "$settings" "$results/settings.png"
press Escape .6
"$app" capture --delay 2
sleep .45
visible IsUnMapped
"$app" cancel
sleep .75
visible IsViewable
"$app" record --rect 270,85,692,290 --fps 12 --no-cursor
window_id '^采集 · NekoPix$' >/dev/null
sleep 2
visible IsUnMapped
press F8 .8
visible IsUnMapped
press F8 1.5
visible IsUnMapped
press F9
wait_for_file mp4
sleep .55
visible IsViewable
ffmpeg -nostdin -v error -i "$folder"/*.mp4 -frames:v 1 "$results/decoded.png"
ffmpeg -nostdin -i "$results/clean.png" -i "$results/decoded.png" \
    -filter_complex '[0:v]crop=322:46:62:73,format=gray[a];[1:v]crop=322:46:62:73,format=gray[b];[a][b]ssim' -f null - >"$results/ssim.log" 2>&1
grep 'SSIM Y:' "$results/ssim.log" |awk -F'SSIM Y:' '{print $2;if($2+0<.975)exit 1}'
echo 'OK  launcher hidden during countdown, recording, pause and continuation, returned after save'
