window_id '^NekoPix$' >/dev/null
sleep .6
shot 265,409,926,322
press l .8
bar=$(window_id '^采集 · NekoPix$')
field=$(window_id '^Fieldnote')
aside=$(awk '/^Aside/{print $2}' "$results/fixture.log")
cover=$(awk '/^Cover/{print $2}' "$results/fixture.log")
count(){ awk '/^wheel/{n++} END{print n+0}' "$results/fixture.log"; }
run_auto(){
    local start=$(count)
    xdotool mousemove --window "$bar" 261 28 sleep .12 click 1 sleep .3 mousemove 640 555
    for _ in {1..35};do
        if (( $(count) >= start+2 ));then return;fi
        sleep .09
    done
    import -window "$bar" "$results/not-started.png"
    echo "Auto did not progress from $start" >&2
    return 1
}
stopped(){
    sleep .35
    local n=$(count)
    sleep .9
    import -window "$bar" "$results/$1.png"
    echo "$1 stopped at $n"
    [[ $(count) == "$n" ]]
}
run_auto
xdotool mousemove 509 313
stopped left-selection
xdotool mousemove 640 555
stopped pointer-returned
run_auto
xdotool windowmap "$aside" windowraise "$aside" windowfocus "$aside"
stopped lost-focus
xdotool windowunmap "$aside" windowfocus "$field"
run_auto
xdotool windowmap "$cover" windowraise "$cover"
[[ $(xdotool getwindowfocus) == "$((field))" ]]
stopped overlap
xdotool windowunmap "$cover"
stopped uncovered
run_auto
xdotool keydown ctrl
stopped modifier
xdotool keyup ctrl
run_auto
xdotool mousemove --window "$bar" 261 28 sleep .01 click 1 sleep .22
stopped paused
snapshot guards
echo 'OK  stopped auto scroll on pointer exit, focus loss, overlap and modifier'
