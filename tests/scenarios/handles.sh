# Pixel checks use the isolated 1280x800 test fixture.
window_id '^NekoPix$' >/dev/null
sleep .8
press Escape .55
pclick(){ xdotool mousemove --window "$pref" "$1" "$2" sleep .08 click 1 sleep .17; }
look(){
    "$app" settings
    pref=$(window_id '^偏好设置 · NekoPix$')
    sleep .65
    pclick 72 288
}
color_at(){
    local v
    v=$(convert "$results/$1.png" -crop "1x1+$2+$3" +repage -depth 8 -format '%[hex:p{0,0}]' info:)
    if [[ ${v:0:6} != "$4" ]]; then echo "Unexpected color at $1 $2 $3, $v instead of $4"; return 1;fi
}
capture(){
    shot 260,128,700,360
    xdotool mousemove 840 364
    snapshot "$1"
}
capture corners
color_at corners 260 128 FFFFFF
color_at corners 259 124 008F7B
color_at corners 610 128 2ED6B9
color_at corners 260 308 2ED6B9
copy_png default
look
import -window "$pref" "$results/default-look.png"
pclick 450 246
pclick 518 286
pclick 454 325
pclick 331 412
pclick 648 370
xdotool key ctrl+a type --delay 35 'FFAB12'
pclick 648 456
xdotool key ctrl+a type --delay 35 '31209B'
xdotool mousemove --window "$pref" 111 62 sleep .4
import -window "$pref" "$results/custom-look.png"
color_at custom-look 248 249 FFAB12
color_at custom-look 248 245 31209B
press ctrl+s .6
capture custom
color_at custom 260 128 FFAB12
color_at custom 610 128 FFAB12
color_at custom 610 124 31209B
copy_png changed
compare -metric AE "$results/default.png" "$results/changed.png" null: 2>"$results/anchor-export.diff"
echo 'OK  corner default, live custom fill, outline, midpoints, clean Ctrl+C'
look
pclick 392 246
pclick 215 414
press ctrl+s .6
capture midpoint
color_at midpoint 260 128 2ED6B9
color_at midpoint 610 124 FFAB12
press Escape .55
look
pclick 430 247
import -window "$pref" "$results/hidden-look.png"
press ctrl+s .6
capture hidden
color_at hidden 610 128 2ED6B9
xdotool mousemove 457 128 mousedown 1 sleep .12 mousemove 457 171 sleep .12 mouseup 1 sleep .35
copy_png resized
[[ $(image_size "$results/resized.png") == 700x317 ]]
echo 'OK  independent visibility, no outline, full-edge resize without visible handles'
