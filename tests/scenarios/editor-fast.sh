# A real GNOME user may hit copy or pin one event before releasing the mouse.
window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .6
aside=$(awk '$1=="Aside"{print $2}' "$results/fixture.log")
xdotool windowmap "$aside" windowraise "$aside" mousemove 378 236
snapshot desktop
begin(){
    xdotool mousemove 378 236 key ctrl+1
    window_id '^截图 · NekoPix$' >/dev/null
    sleep .32
}
check(){
    timeout 4 xclip -selection clipboard -t image/png -o >"$results/$1.png"
    [[ $(image_size "$results/$1.png") == "${2%%+*}" ]]
    convert "$results/desktop.png" -crop "$2" +repage "$results/reference.png"
    compare -metric AE "$results/reference.png" "$results/$1.png" null: 2>"$results/$1.diff"
}
begin
xdotool mousemove 463 250 mousedown 1 sleep .08 mousemove 536 254 sleep .09 key Escape mouseup 1 sleep .25 key ctrl+c sleep .5
check cancel 151x85+312+201
echo 'OK  Esc during outward resize restores original candidate'
begin
xdotool mousemove 343 222 mousedown 1 sleep .1 mousemove 406 252 sleep .12 key ctrl+c mousemove 441 266 mouseup 1 sleep .55
check copy 98x44+343+222
echo 'OK  early Ctrl+C copies the final release position'
begin
xdotool mousemove 463 244 mousedown 1 sleep .12 mousemove 488 244 sleep .1 key ctrl+c sleep .12 click 3 mouseup 1 sleep .25
window_id '^截图 · NekoPix$' >/dev/null
xdotool mousemove 463 244 mousedown 1 sleep .1 mousemove 493 244 sleep .12 key 2 mousemove 510 244 mouseup 1
window_id '^贴图 · NekoPix$' >/dev/null
sleep .7
press ctrl+c .5
check pin 198x85+312+201
echo 'OK  right click cancels pending copy and 2 pins the next completed resize'
