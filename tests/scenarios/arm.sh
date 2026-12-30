source tests/arm-helpers.sh
yoff=0
if [[ $suite == gnome* ]];then
    field=$(window_id '^Fieldnote')
    yoff=$(xwininfo -id "$field"|awk '/Absolute upper-left Y:/{print $4}')
fi
home=$(wait_arm '^NekoPix$')
wait_pixels "$home" home 'p{236,91}.r<.1&&p{236,91}.g>.36&&p{236,91}.g<.58'
xdotool key ctrl+1
wait_arm '^截图 · NekoPix$' >/dev/null
sleep 5
xdotool mousemove 254 "$((85+yoff))" mousedown 1 sleep .4 mousemove 1210 "$((468+yoff))" sleep 1 mouseup 1 sleep 2 key a sleep .7 mousemove 546 "$((158+yoff))" mousedown 1 sleep .5 mousemove 398 "$((248+yoff))" sleep 1 mouseup 1 sleep 2
wait_pixels root selection "p{472,$((204+yoff))}.r>.9&&p{472,$((204+yoff))}.g<.5"
if [[ $suite == gnomearm-compact ]];then
    xdotool mousemove 1015 "$((503+yoff))" sleep .4 click 1 sleep .8 mousemove --window "$field" 56 100 sleep .6 key Shift_L sleep .6 key c
    wait_text sampled 'rgb(88, 221, 191)'
    [[ $(cat "$results/sampled.txt") == 'rgb(88, 221, 191)' ]]
    echo 'OK  ARM64 picker samples an undimmed RGB pixel without losing the arrow'
fi
xdotool key 2
pin=$(wait_arm '^贴图 · NekoPix$')
[[ $(xwininfo -id "$pin" |awk '/Width:/{print $2}') == "$((956+2*pin_margin))" ]]
point="$((218+pin_margin)),$((119+pin_margin))"
wait_pixels "$pin" pin "p{$point}.r>.9&&p{$point}.g<.5"
xprop -id "$pin" _NET_WM_STATE |grep -q _NET_WM_STATE_ABOVE
xdotool mousemove --window "$pin" 210 161 sleep .25 click 3
menu=$(wait_arm '^贴图操作 · NekoPix$')
for i in {1..100};do
    if [[ $(xdotool getwindowfocus -f) == "$((menu))" ]];then break;fi
    sleep .3
done
sleep .8
[[ $(xdotool getwindowfocus -f) == "$((menu))" ]]
if [[ $suite == gnomearm-compact ]];then
    wait_width(){
        for _ in {1..120};do
            if [[ $(xwininfo -id "$menu" |awk '/Width:/{print $2}') == "$1" ]];then return;fi
            sleep .4
        done
        return 1
    }
    wait_width 232
    # No preferences file is preloaded. Drag the top item below the third.
    xdotool mousemove --window "$menu" 65 22 sleep .4 mousedown 1 sleep .25 mousemove --window "$menu" 65 86 sleep .6 mouseup 1
    for _ in {1..100};do
        if python3 -c 'import json,sys;sys.exit(json.load(open(sys.argv[1]))["pin_menu_items"][:3]!=["pen","save-as","copy"])' "$XDG_CONFIG_HOME/neko-pix/options.json" 2>/dev/null;then break;fi
        sleep .4
    done
    python3 -c 'import json,sys;assert json.load(open(sys.argv[1]))["pin_menu_items"][:3]==["pen","save-as","copy"]' "$XDG_CONFIG_HOME/neko-pix/options.json"
    echo "OK  ARM64 default compact menu and direct drag saved"
    xdotool key Right
    wait_width 414
    xdotool key Left
    wait_width 232
    [[ $(xdotool getwindowfocus -f) == "$((menu))" ]]
    echo 'OK  ARM64 compact menu expands and returns without losing focus'
fi
xdotool key Escape
for i in {1..80};do
    if [[ $(xdotool getwindowfocus -f) == "$((pin))" ]];then break;fi
    sleep .25
done
[[ $(xdotool getwindowfocus -f) == "$((pin))" ]]
echo 'OK  ARM64 pin menu stays open and Escape restores pin focus'
xdotool key ctrl+shift+s
wait_for_file png
images=("$folder"/*.png)
[[ $(image_size "${images[0]}") == 956x383 ]]
convert "${images[0]}" -format '%[fx:p{218,119}.r>.9&&p{218,119}.g<.5]' info: |grep -qx 1
echo "OK  ARM64 real window, passive hotkey, selection, arrow, above and saved pixels"

if [[ $suite == arm ]];then
    # Invoke the native preview from a clean, full-screen fixture. The
    # first Ctrl+C after mapping must copy its pixels, not a stale selection.
    xdotool key Escape sleep 2 mousemove 610 380
    snapshot arm-desktop
    printf 'reset' | xclip -selection clipboard -i >"$results/reset.log" 2>&1
    xdotool key ctrl+1
    wait_arm '^截图 · NekoPix$' >/dev/null
    xdotool key ctrl+c
    for _ in {1..150};do
        # xclip can successfully return the previous plain-text marker
        # even when asked for image/png. Wait for a real PNG signature.
        if timeout 6 xclip -selection clipboard -o -t image/png >"$results/arm-copy.png" 2>/dev/null &&
            [[ $(head -c 8 "$results/arm-copy.png" | od -An -tx1 | tr -d ' \n') == 89504e470d0a1a0a ]];then break;fi
        sleep .4
    done
    compare -metric AE "$results/arm-desktop.png" "$results/arm-copy.png" null: 2>"$results/arm-copy.diff"
    echo 'OK  ARM64 Ctrl+C copied the full hovered window without overlays'
fi

# Optional end-to-end ARM engine runs use the caller's native AArch64
# Tesseract (or an emulated copy) and an installed Chinese language pack.
if [[ "${ARM_EXTRA:-0}" == 1 ]];then
    if [[ $suite != arm ]];then xdotool key Escape sleep 2;fi
    "$app" capture --rect "270,$((87+yoff)),400,83"
    wait_arm '^截图 · NekoPix$' >/dev/null
    sleep 5
    printf 'not-ready' | xclip -selection clipboard -i >"$results/clipboard.log" 2>&1
    xdotool key ctrl+shift+x
    for _ in {1..100};do
        if timeout 1 xclip -selection clipboard -o -t UTF8_STRING >"$results/text.txt" && grep -q 'Edge Station 2048' "$results/text.txt";then break;fi
        sleep .75
    done
    grep -q 'Edge Station 2048' "$results/text.txt"
    tr -d ' ' <"$results/text.txt" |grep -q 设备性能概览
    echo 'OK  ARM64 quick OCR on a mixed Chinese/English selection'
    xdotool mousemove 42 62
    printf '2016 offline 设备' | xclip -selection clipboard -i >"$results/clipboard.log" 2>&1
    "$app" qr
    pin=$(wait_arm '^贴图 · NekoPix$')
    xdotool sleep 6 windowactivate "$pin" key ctrl+shift+s
    for _ in {1..60}; do
        files=("$folder"/*.png)
        if (( ${#files[@]}>=2 ));then break;fi
        sleep .7
    done
    "$app" scan "${files[1]}" --json > "$results/qr.json"
    grep -q '2016 offline 设备' "$results/qr.json"
    echo 'OK  ARM64 create and decode UTF-8 QR'
    xdotool key Escape sleep 2
    "$app" capture --rect "265,$((409+yoff)),926,322"
    wait_arm '^截图 · NekoPix$' >/dev/null
    sleep 5
    xdotool key l
    bar=$(wait_arm '^采集 · NekoPix$')
    sleep 4
    xdotool mousemove 555 573 click 5 sleep 2 click 5 sleep 2 click 5 sleep 3
    import -window "$bar" "$results/scroll.png"
    xdotool mousemove --window "$bar" 451 28 click 1
    pin=$(wait_arm '^贴图 · NekoPix$')
    xdotool sleep 6 windowactivate "$pin" key ctrl+shift+s
    for _ in {1..65}; do
        files=("$folder"/*.png)
        if (( ${#files[@]}>=3 ));then break;fi
        sleep .8
    done
    [[ $(image_size "${files[2]}") == 926x598 ]]
    echo 'OK  ARM64 real scroll and pin export 926x598'
fi
