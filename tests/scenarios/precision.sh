# Exercise gestures on a real, stationary desktop and verify every copied pixel.
window_id '^NekoPix$' >/dev/null
sleep .8
press Escape .5
xdotool mousemove 612 388
snapshot desktop
editor_closed(){
    if xwininfo -root -tree |grep -F '"截图 · NekoPix"' >/dev/null;then
        echo "Capture window still open after $1"
        return 1
    fi
}
expect_region(){
    local name=$1 expected=$2
    copy_png "$name"
    editor_closed "$name"
    local actual
    actual=$(image_size "$results/$name.png")
    echo "$name  $actual -> $expected"
    [[ $actual == "${expected%%+*}" ]]
    convert "$results/desktop.png" -crop "$expected" +repage "$results/ref.png"
    compare -metric AE "$results/ref.png" "$results/$name.png" null: 2>"$results/$name.diff"
}
capture_now(){
    press ctrl+1 .5
    window_id '^截图 · NekoPix$' >/dev/null
}
capture_now
snapshot candidate
expect_region pointer 1280x800+0+0
echo 'OK  stationary candidate, direct Ctrl+C and close'
xdotool mousemove 160 192
capture_now
xdotool keydown alt sleep .5
snapshot lens
xdotool keyup alt
press c .35
editor_closed color
value=$(xclip -selection clipboard -o -t UTF8_STRING)
expected=$(convert "$results/desktop.png" -format '#%[hex:p{160,192}]' info: |cut -c1-7)
echo "color $value $expected"
[[ "${value^^}" == "${expected^^}" ]]
echo 'OK  C picks true RGB and exits'
capture_now
xdotool keydown Shift
drag 470 320 310 200
xdotool keyup Shift
expect_region square 160x160+310+160
capture_now
select_area 290 122 670 346
# Entire border, not just corner and middle handles. Grabbing 3px in
# from the right edge does not lose 3px during movement.
drag 667 186 709 238
expect_region edge 422x224+290+122
shot 290,122,380,224
xdotool keydown Shift
drag 471 200 554 232
xdotool keyup Shift
expect_region axis 380x224+373+122
shot 290,122,381,225
xdotool mousemove 671 347 mousedown 1 sleep .1 keydown Alt_L sleep .1 mousemove 694 362 sleep .2 mouseup 1 keyup Alt_L sleep .3
expect_region centered 427x255+267+107
capture_now
xdotool mousemove 290 122 mousedown 1 sleep .08 mousemove 670 346 sleep .14 keydown space sleep .14 mousemove 726 361 sleep .24 keyup space sleep .18 mousemove 744 389 sleep .23 mouseup 1 sleep .18
expect_region pan 398x252+346+137
shot 290,122,380,224
xdotool mousemove 670 346 mousedown 1 sleep .1 mousemove 742 368 sleep .2 key Escape sleep .15 mouseup 1 sleep .2
expect_region cancel 380x224+290+122
shot 290,122,380,224
xdotool mousemove 510 284 click 4 sleep .3 key ctrl+Left sleep .2 key shift+Up sleep .18 key Right sleep .16
expect_region keys 383x225+289+122
capture_now
drag 1279 799 700 414
expect_region bottom 580x386+700+414
echo 'OK  square, full-edge grab, axis lock, Alt symmetry, Space pan, Esc, wheel, keyboard edges and last pixel'
