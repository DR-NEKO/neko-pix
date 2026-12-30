# Fieldnote's first mint bar is a known opaque #58DDBF. Measure relative
# to the client window so the GNOME panel does not offset the sample.
home=$(window_id '^NekoPix$')
sleep .9
import -window "$home" "$results/home.png"
field=$(window_id '^Fieldnote')
read -r x y < <(xwininfo -id "$field"|awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x+56,$4+100}')
sample(){ xdotool mousemove "$x" "$y" sleep .25; }
picker(){ window_id '^截图 · NekoPix$' >/dev/null; sleep .55; sample; }
expect(){
    sleep .25
    local value
    value=$(timeout 4 xclip -selection clipboard -o -t UTF8_STRING)
    echo "expected $1, copied $value"
    [[ $value == "$1" ]]
}
xdotool mousemove --window "$home" 229 32 sleep .15 click 1
picker
snapshot picker
xdotool click 1
expect '#58DDBF'
press ctrl+1 .55
press F2 .35
sample
xdotool click 5 sleep .3
snapshot rgb
press ctrl+c
expect 'rgb(88, 221, 191)'
echo 'OK  main panel, Ctrl+1 F2, wheel, click and keyboard copy'
"$app" pick-color
picker
press Tab
press Tab
press Return
expect 'hsl(166, 66%, 61%)'
shot
snapshot toolbar
click 1015 503
sample
press 1 .2
xdotool click 1
expect '#58DDBF'
for n in 4 5 6 7 8 9 0; do
    press F2 .15
    sample
    press "$n" .15
    if [[ $n == 6 ]];then snapshot cmyk;fi
    press c .25
    case "$n" in
        4) expect 'hsv(166, 60%, 87%)';;
        5) expect 'rgba(88, 221, 191, 1)';;
        6) expect 'cmyk(60%, 0%, 14%, 13%)';;
        7) expect '#58ddbf';;
        8|0) expect '0x58DDBF';;
        9) expect "$x, $y";;
    esac
done
press F2
sample
press 9
press Right
xdotool click 1
expect "$((x+1)), $y"
press F2
press Escape
copy_png retained
[[ $(image_size "$results/retained.png") == 956x383 ]]
echo 'OK  all formats, 1 px nudge, Escape and image copy after sampling'
"$app" settings
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .6
xdotool mousemove --window "$pref" 72 288 click 1 sleep .35
xdotool mousemove --window "$pref" 530 375 click --repeat 24 --delay 70 5 sleep .4 click --repeat 4 --delay 80 4 sleep .4
import -window "$pref" "$results/settings.png"
xdotool mousemove --window "$pref" 649 270 click 1 sleep .45
xdotool mousemove --window "$pref" 530 375 click --repeat 3 --delay 80 5 sleep .4
printf '%s' '#{hex_lower} @ {x},{y}' | xclip -selection clipboard -i >"$results/custom.log" 2>&1
xdotool mousemove --window "$pref" 350 317 click 1 sleep .18 key ctrl+a sleep .1 key ctrl+v sleep .4
import -window "$pref" "$results/template.png"
press ctrl+s .65
python3 - "$XDG_CONFIG_HOME/neko-pix/options.json" <<'PY'
import json, sys
with open(sys.argv[1]) as f:
    prefs = json.load(f)
assert prefs["color_pairs"][prefs["active_color_pair"]][0] == "Custom"
assert prefs["color_template"] == "#{hex_lower} @ {x},{y}"
PY
"$app" pick-color
picker
press Return
expect "#58ddbf @ $x,$y"
"$app" pick-color
picker
xdotool click 3 sleep .4
if xwininfo -root -tree |grep -F '"截图 · NekoPix"' >/dev/null;then exit 1;fi
expect "#58ddbf @ $x,$y"
echo 'OK  saved template default and cancel without modifying the clipboard'
