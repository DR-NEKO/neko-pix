window_id '^NekoPix$' >/dev/null
field=$(window_id '^Fieldnote')
sleep 1
press Escape .55
NPIX_SYNTHETIC_LIVE="$results/value" python3 tests/fixture.py >"$results/source.log" 2>&1 &
srcpid=$!
src=$(window_id '^North Station')
sleep .65
xdotool windowmove "$src" 84 151 windowactivate "$src" sleep .7
read -r left top < <(xwininfo -id "$src"|awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x,$4}')
echo "Source $src at $left $top"
newpin(){
    shot "$((left-38)),$((top+47)),516,231"
    press alt+w .75
    pin=$(window_id '^窗口贴图 · NekoPix$')
    xdotool windowmove "$pin" 754 389 mousemove 657 216 sleep .8
    xprop -id "$pin" _NET_WM_STATE|grep -q _NET_WM_STATE_ABOVE
}
snaplive(){ import -window "$pin" "$results/$1.png"; }
value(){
    echo "$1" >"$results/value"
    sleep .85
}
check(){
    local color
    xdotool windowactivate "$pin" sleep .4
    copy_png "$1"
    [[ $(image_size "$results/$1.png") == 478x231 ]]
    color=$(convert "$results/$1.png" -format '%[hex:p{24,20}]' info:)
    echo "$1 $color"
    [[ $color == "$2"* ]]
}
newpin
snapshot live
check initial 126958
xdotool windowmove "$src" 110 200 windowactivate "$field" mousemove 123 256 sleep .7
value 1
snapshot covered
check covered-frame B64346
xdotool mousemove --window "$pin" 125 110 sleep .6
snaplive following
press 1
copy_png turned
[[ $(image_size "$results/turned.png") == 231x478 ]]
value 2
press 0
check reset 435AD6
press 3
press 4
press 0
check transforms 435AD6
compare -metric AE "$results/reset.png" "$results/transforms.png" null: 2>"$results/reset-diff"
echo 'OK  center chosen, overlap cropped, live behind another window, source motion and transforms'
xdotool mousemove 123 210 windowminimize "$src" sleep 1.1
xprop -id "$src" WM_STATE _NET_WM_STATE
value 3
snaplive minimized
check paused 435AD6
xdotool windowactivate "$src" sleep 1.2
check resumed 7739B2
value 2
check again 435AD6
xdotool windowsize "$src" 226 194 sleep 1
value 0
snaplive small
check reduced 435AD6
xdotool windowsize "$src" 578 368 sleep 1.1
check enlarged 126958
echo 'OK  minimized or too small retains the last frame, restore resumes the same client'
xdotool mousemove --window "$pin" 105 115 keydown ctrl click 5 keyup ctrl sleep .55
old=$(xprop -id "$pin" _NET_WM_WINDOW_OPACITY)
before=$(xdotool getwindowgeometry --shell "$pin")
press p .65
[[ $(window_id '^贴图 · NekoPix$') == "$pin" ]]
[[ $(xprop -id "$pin" _NET_WM_WINDOW_OPACITY) == "$old" && $(xdotool getwindowgeometry --shell "$pin") == "$before" ]]
value 1
check frozen 126958
press space .75
window_id '^截图 · NekoPix$' >/dev/null
press Escape .65
xdotool windowactivate "$pin" sleep .3
press Escape .65
echo 'OK  P freezes one image preserving geometry, opacity and editing'
xdotool windowmove "$src" "$left" "$top" windowactivate "$src" sleep .8
newpin
check second B64346
kill "$srcpid"
sleep 1
snaplive closed
check retained B64346
press Escape
echo 'OK  source closed, pin retains its image until dismissed'
