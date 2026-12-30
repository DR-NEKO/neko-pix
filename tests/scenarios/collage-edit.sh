window_id '^NekoPix$' >/dev/null
sleep 1
shot 260,85,330,170
press 2 .7
shot 701,187,250,102
press 2 .75
"$app" pins
lib=$(window_id '^贴图与历史 · NekoPix$')
sleep .7
press ctrl+a
import -window "$lib" "$results/batch.png"
press ctrl+j 1.05
dialog=$(window_id '^拼图 · NekoPix$')
snap(){ sleep .24; import -window "$dialog" "$results/$1.png"; }
hit(){ xdotool mousemove --window "$dialog" "$1" "$2" sleep .18 click 1 sleep .32; }
snap initial
hit 900 78
hit 803 341
hit 996 241
hit 911 277
snap transparent
# The checker must stop at the visible canvas boundary.
convert "$results/transparent.png" -format '%[fx:p{122,513}.b>p{122,513}.r+0.026]' info: |grep -qx 1
copy_png alpha
echo "Transparent $(image_size "$results/alpha.png")"
[[ $(image_size "$results/alpha.png") == 618x194 ]]
convert "$results/alpha.png" -format '%[fx:p{0,0}.a==0&&p{617,193}.a==0]' info: |grep -qx 1
xdotool mousemove --window "$dialog" 194 340 mousedown 1 sleep .25 mousemove --window "$dialog" 560 340 sleep .38 mouseup 1 sleep .32
printf 'next'|xclip -selection clipboard -i >"$results/xclip.log" 2>&1
copy_png reordered
if compare -metric AE "$results/alpha.png" "$results/reordered.png" null: 2>"$results/order";then exit 1;fi
press 3
xdotool mousemove --window "$dialog" 570 342 mousedown 1 sleep .25 mousemove --window "$dialog" 498 341 sleep .4
snap snap
xdotool mouseup 1 sleep .3
xclip -selection clipboard -t image/png -i packaging/neko-pix.png >"$results/clip.log" 2>&1
press ctrl+v .8
snap pasted
press 2 .35
copy_png new
[[ $(image_size "$results/new.png") == 760x194 ]]
hit 894 127
snap sources
press ctrl+d .8
press Escape .5
echo 'OK  multi-select pins, alpha corners, padding, live reorder and free guides, paste PNG and sources'
