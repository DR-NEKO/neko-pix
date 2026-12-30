window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .5
field=$(window_id '^Fieldnote')
read -r x y < <(xwininfo -id "$field"|awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x+56,$4+100}')
sample(){ xdotool mousemove "$x" "$y" sleep .23; }
check_clip(){
    local actual
    actual=$(timeout 4 xclip -selection clipboard -o -t UTF8_STRING)
    echo "expected $1, copied $actual"
    [[ $actual == "$1" ]]
}
# Test an unmoved cursor, a moving cursor and a tap vs. a key chord.
sample
press ctrl+1 .55
snapshot automatic
# Verify the actual center pixel and swatch, not just the clipboard path.
lens_pixels(){
    convert "$results/$1.png" -format "%[hex:p{$((x+141)),$((y+76))}] %[hex:p{$((x+35)),$((y+154))}]" info:
}
[[ $(lens_pixels automatic) == '58DDBF 58DDBF' ]]
press c .4
check_clip '#58DDBF'
if xwininfo -root -tree |grep -F '"截图 · NekoPix"' >/dev/null;then exit 1;fi
xdotool mousemove 780 530
press ctrl+1 .55
sample
press Shift_L
snapshot rgb
press c .4
check_clip 'rgb(88, 221, 191)'
echo 'OK  Ctrl+1 then C, Shift tap, hover and exit'
press ctrl+1 .52
press shift+Right
sample
press Shift_L .16
press Shift_L .16
press c .4
check_clip '#58DDBF'
press ctrl+1 .52
select_area 254 85 1210 468
snapshot toolbar
click 1015 503
sample
press Shift_L
snapshot clicked
press Shift_L .16
press Shift_L .16
press c .45
check_clip 'rgb(88, 221, 191)'
copy_png retained
[[ $(image_size "$results/retained.png") == 956x383 ]]
echo 'OK  Shift chord, normal drag, toolbar picker, Shift then C and retained selection'
"$app" settings
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .7
xdotool mousemove --window "$pref" 72 288 click 1 sleep .3
xdotool mousemove --window "$pref" 530 375 click --repeat 18 --delay 70 5 sleep .4 click --repeat 4 --delay 80 4 sleep .4
import -window "$pref" "$results/options.png"
xdotool mousemove --window "$pref" 686 408 click 1 sleep .3
press ctrl+s .7
grep -q '"auto_lens": false' "$XDG_CONFIG_HOME/neko-pix/options.json"
sample
press ctrl+1 .6
snapshot disabled
[[ $(lens_pixels disabled) != '58DDBF 58DDBF' ]]
xdotool keydown alt sleep .3
snapshot temporary
xdotool keyup alt
[[ $(lens_pixels temporary) == '58DDBF 58DDBF' ]]
press c .4
check_clip '#58DDBF'
echo 'OK  automatic center and swatch, saved off switch, Alt preview and direct C'
