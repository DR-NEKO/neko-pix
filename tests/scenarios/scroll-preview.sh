# 1280x800 fixture. Verify the actual image region, not just a size label.
window_id '^NekoPix$' >/dev/null
sleep 1
press Escape .5
field=$(window_id '^Fieldnote')
top=$(xwininfo -id "$field"|awk '/Absolute upper-left Y:/{print $4}')
xdotool mousemove 657 557
snapshot original
shot "265,$((409+top)),926,322"
press l 1.25
bar=$(window_id '^采集 · NekoPix$')
side=$(window_id '^长图预览 · NekoPix$')
read -r x y width height < <(xwininfo -id "$side" |awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{y=$4} /Width:/{w=$2} /Height:/{print x,y,w,$2}')
(( x >= 0 && x+width < 265 && y >= 0 && y+height <= 800 ))
[[ $(xdotool getwindowfocus -f) != "$((side))" ]]
preview(){
    import -window "$side" -crop "$((width-32))x$((height-90))+16+45" "$results/$1.png"
}
preview initial
snapshot start
for img in original start;do
    convert "$results/$img.png" -crop "926x322+265+$((409+top))" +repage "$results/$img-crop.png"
done
compare -metric AE "$results/original-crop.png" "$results/start-crop.png" null: 2>"$results/uncovered.diff"
xdotool mousemove 657 557 click 5 sleep .5 click 5 sleep .55 click 5 sleep .8
preview updated
snapshot stitched
if compare -metric AE "$results/initial.png" "$results/updated.png" null: 2>"$results/updates.diff";then
    echo 'Side image did not change' >&2
    exit 1
fi
xdotool mousemove --window "$bar" 413 28 click 1 sleep .6
window_id '^裁剪长图 · NekoPix$' >/dev/null
xwininfo -id "$side" |grep -q 'Map State: IsUnMapped'
press Escape .7
xwininfo -id "$side" |grep -q 'Map State: IsViewable'
xdotool mousemove --window "$bar" 451 28 click 1 sleep .9
window_id '^贴图 · NekoPix$' >/dev/null
if xwininfo -id "$side" >/dev/null 2>&1; then echo 'Preview leaked after finish'; exit 1;fi
press ctrl+shift+s .6
wait_for_file png
[[ $(image_size "$folder"/*.png) = 926x598 ]]
echo 'OK  live stitched preview outside selection, hide on review, resume, close on completion'
