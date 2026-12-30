source tests/arm-helpers.sh
field=$(window_id '^Fieldnote')
home=$(wait_arm '^NekoPix$')
wait_pixels "$home" home 'p{236,91}.r<.1&&p{236,91}.g>.36&&p{236,91}.g<.58'
read -r x y < <(xwininfo -id "$field"|awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x+56,$4+100}')
xdotool mousemove "$x" "$y" sleep .3 key ctrl+1
wait_arm '^截图 · NekoPix$' >/dev/null
point="$((x+141)),$((y+76))"
swatch="$((x+35)),$((y+154))"
wait_pixels root lens "p{$point}.g>.83&&p{$point}.r<.4&&p{$swatch}.g>.83&&p{$swatch}.r<.4"
if [[ $suite == gnomearm-pair ]];then
    xdotool key c
    wait_text picked 'hsl(166, 66%, 61%)'
    [[ $(cat "$results/picked.txt") == 'hsl(166, 66%, 61%)' ]]
    echo 'OK  ARM64 first slot overrides 0.9.11 standalone HEX on Ctrl+1 and C'
    return
fi
xdotool key Shift_L sleep .4 key Shift_L sleep .4 key Shift_L sleep .6 key c
wait_text picked 'rgb(88, 221, 191)'
[[ $(cat "$results/picked.txt") == 'rgb(88, 221, 191)' ]]
echo 'OK  ARM64 auto lens on a stationary pointer, Shift then C'
