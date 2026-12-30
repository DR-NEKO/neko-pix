# An override-redirect window at (312,201), 151x85. Do not click to
# confirm it before dragging the border. Exercise both sides of the line.
window_id '^NekoPix$' >/dev/null
sleep .7
press Escape .5
aside=$(awk '$1=="Aside"{print $2}' "$results/fixture.log")
xdotool windowmap "$aside" windowraise "$aside" mousemove 378 236
snapshot desktop
candidate(){
    xdotool mousemove 378 236 key ctrl+1
    window_id '^截图 · NekoPix$' >/dev/null
    sleep .32
}
verify(){
    copy_png "$1"
    [[ $(image_size "$results/$1.png") == "${2%%+*}" ]]
    convert "$results/desktop.png" -crop "$2" +repage "$results/reference.png"
    compare -metric AE "$results/reference.png" "$results/$1.png" null: 2>"$results/$1.diff"
}
candidate
drag 312 219 269 260
verify left 194x85+269+201
candidate
drag 416 201 440 153
verify top 151x133+312+153
candidate
# Five pixels outside the right edge. The first move must not jump by five.
drag 468 263 507 240
verify right 190x85+312+201
candidate
drag 339 286 321 330
verify bottom 151x129+312+201
candidate
drag 463 286 541 354
verify corner 229x153+312+201
candidate
xdotool mousemove 463 250 mousedown 1 sleep .12 mousemove 427 247 sleep .18 key Escape mouseup 1 sleep .2
verify cancel 151x85+312+201
candidate
drag 343 222 441 266
verify interior 98x44+343+222
echo 'OK  resize the unconfirmed window at any edge, corner, cancel and start a fresh selection'
