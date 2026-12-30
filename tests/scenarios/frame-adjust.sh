window_id '^NekoPix$' >/dev/null
sleep 1.1
shot 263,190,638,275
xdotool mousemove 40 40
press shift+b .85
drag 900 302 960 302
drag 896 342 927 342
drag 909 382 936 382
drag 929 422 884 422
click 1015 460
click 829 540
click 1038 382
press ctrl+b .6
snapshot custom
expected=$(python3 - "$XDG_CONFIG_HOME/neko-pix/options.json" <<'CHECK'
import json,sys
a=json.load(open(sys.argv[1]))['favorite_frame']
print(a,file=sys.stderr)
assert 76<a['radius']<100 and 4<a['border']<13
assert 81<a['margin']<110 and a['shadow']<=1
assert a['paper']==0 and a['ink']==0x4079ed
p=a['border']+a['margin']
print(f'{638+2*p}x{275+2*p}')
CHECK
)
press ctrl+t .8
window_id '^贴图 · NekoPix$' >/dev/null
xdotool mousemove 55 40 sleep .45
snapshot idle
# Position relative to the pin so this also works with a GNOME Shell panel.
pwin=$(window_id '^贴图 · NekoPix$')
read -r left top < <(xwininfo -id "$pwin" |awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x,$4}')
xwininfo -id "$pwin" -shape | tail -6
left=$((left+pin_margin)); top=$((top+pin_margin))
echo "idle at $left $top"
check(){ convert "$results/idle.png" -format "%[fx:$1]" info: |grep -qx 1; }
# The desktop is light at this point, not the old dark matte.
check "p{$((left+52)),$((top+107))}.r>.65"
check "p{$((left+100)),$((top+200))}.b>.78&&p{$((left+100)),$((top+200))}.r<.5"
hit(){ xdotool getmouselocation --shell|sed -n 's/^WINDOW=//p'; }
xdotool mousemove "$((left+48))" "$((top+84))" sleep .3
gap=$(hit)
xdotool mousemove "$((left+365))" "$((top+170))" sleep .35
visible=$(hit)
echo "hole=$gap solid=$visible"; xwininfo -id "$pwin" -shape|tail -5
[[ $visible != "$gap" ]]
snapshot pin
press alt+p .4
snapshot through
[[ $(hit) != "$visible" ]]
xdotool mousemove "$((left+32))" "$((top+14))" sleep .25 click 1 sleep .45
xdotool mousemove "$((left+365))" "$((top+170))" sleep .4
[[ $(hit) = "$visible" ]]
echo 'OK  transparent margin shows the desktop, input skips the empty area, recovery stays reachable'
copy_png custom-out
[[ $(image_size "$results/custom-out.png") == "$expected" ]]
convert "$results/custom-out.png" -format '%[fx:p{2,2}.a==0&&p{400,196}.a==1]' info: |grep -qx 1
echo "OK  drag, fine tune, custom colors and transparent pin at $expected"
