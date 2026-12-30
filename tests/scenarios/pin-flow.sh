# One session, no manual activation of the owner between operations.
window_id '^NekoPix$' >/dev/null
sleep .85
press Escape .5
field=$(window_id '^Fieldnote')
xdotool windowsize "$field" 1160 730 mousemove 42 68 sleep .5
press ctrl+1 .4
select_area 180 124 720 418
press 2 .55
pin=$(window_id '^贴图 · NekoPix$')
copy_png source
[[ $(image_size "$results/source.png") = 540x294 ]]
xdotool mousemove 32 64
snapshot clean
open_pin_menu(){
    xdotool mousemove --window "$pin" 171 126 sleep .2 click 3
    menu=$(window_id '^贴图操作 · NekoPix$')
    sleep .38
}
closed(){
    ! xwininfo -root -tree | grep -F '"贴图操作 · NekoPix"' >/dev/null
}
errors=0
open_pin_menu
printf stale | xclip -selection clipboard -i >"$results/reset.log" 2>&1
press ctrl+c .4
if closed && timeout 4 xclip -selection clipboard -o -t image/png >"$results/menu-copy.png" &&
    compare -metric AE "$results/source.png" "$results/menu-copy.png" null: 2>"$results/menu.diff";then
    echo 'OK  Ctrl+C with pin popup focused copies the owner'
else
    echo 'Missing menu shortcut'
    errors=1
    if ! closed;then press Escape .35;fi
fi
# Mouse stays over the pin throughout keyboard navigation. Down selects
# the first enabled item, then the two-column menu moves by rows.
press F10 .4
menu=$(window_id '^贴图操作 · NekoPix$')
printf reset | xclip -selection clipboard -i >"$results/key-reset.log" 2>&1
xdotool key --delay 72 Down Down Down Right
snapshot keyboard
press Return .45
closed
timeout 4 xclip -selection clipboard -o -t image/png >"$results/key-copy.png"
compare -metric AE "$results/source.png" "$results/key-copy.png" null: 2>"$results/key.diff"
echo 'OK  F10, arrows and Enter copy the owner and close the menu'
open_pin_menu
snapshot opened
press ctrl+1 .5
window_id '^截图 · NekoPix$' >/dev/null
press ctrl+a
copy_png captured
# Ignore panel clock and desktop edges. The pin, menu and toolbar fit in this crop.
for img in clean captured;do
    convert "$results/$img.png" -crop 955x655+82+70 +repage "$results/$img-crop.png"
done
if compare -metric AE "$results/clean-crop.png" "$results/captured-crop.png" "$results/overlay.png" 2>"$results/overlay.diff";then
    echo 'OK  capture from open pin menu has no popup or toolbar'
else
    echo "Leaked overlay pixels $(cat "$results/overlay.diff")"
    errors=1
fi
open_pin_menu
"$app" toggle
sleep .48
if closed;then
    echo 'OK  hiding the pin also closes its popup'
else
    echo 'Menu survived hidden owner'
    errors=1
    press Escape
fi
"$app" toggle
sleep .55
[[ $errors = 0 ]]
