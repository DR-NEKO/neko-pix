window_id '^NekoPix$' >/dev/null
sleep 1
press Escape .6
receiver(){
    python3 -u tests/paste-fixture.py "$1" >"$results/$1.log" 2>&1 &
    client=$!
    target=$(window_id '^Paste demo$')
    sleep .8
    xdotool windowmove "$target" 29 448 windowactivate "$target" sleep .6
}
ready(){
    echo "Initial focus $(xdotool getwindowfocus) target $target"
    xprop -root _NET_ACTIVE_WINDOW
    shot 270,85,310,86
    overlay=$(window_id '^截图 · NekoPix$')
    echo "Capture focus $(xdotool getwindowfocus) editor $overlay"
    xprop -root _NET_ACTIVE_WINDOW
    press ctrl+shift+v .6
    snapshot "arm-$1"
}
kind=gtk
if [[ $suite == qt-paste ]];then kind=qt;fi
receiver "$kind"
ready "$kind"
press Return .9
echo "Restored focus $(xdotool getwindowfocus || true)"
xprop -root _NET_ACTIVE_WINDOW
snapshot after
cat "$results/$kind.log"
grep -q 'accepted 310x86' "$results/$kind.log"
echo "OK  verified target $kind pasted the actual image"
sleep 1.1
xdotool windowactivate "$target" sleep .45
shot 270,85,310,86
press Return .85
[[ $(grep -c '^accepted' "$results/$kind.log") == 1 ]]
echo 'OK  opt-in resets each capture'
xdotool windowactivate "$target" sleep .45
ready cancel
press ctrl+shift+v .3
press Return .75
[[ $(grep -c '^accepted' "$results/$kind.log") == 1 ]]
echo 'OK  opt-in can be undone before confirming'
xdotool windowactivate "$target" sleep .45
ready safety
kill "$client"
sleep .4
receiver replacement
sleep .4
xdotool windowfocus "$overlay" sleep .35
press Return .85
snapshot lost
timeout 3 xclip -selection clipboard -t image/png -o >"$results/fallback.png"
[[ $(image_size "$results/fallback.png") == 310x86 ]]
if grep -q '^accepted' "$results/replacement.log";then echo 'Unexpected paste to replacement';exit 1;fi
echo 'OK  vanished client falls back to copying without changing focus'
