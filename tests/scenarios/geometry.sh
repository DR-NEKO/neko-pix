home=$(window_id '^NekoPix$')
sleep 1.15
geometry(){
    xdotool getwindowgeometry --shell "$1" |awk -F= '/^(X|Y|WIDTH|HEIGHT)=/{print $2}' |xargs
}
read -r sw sh < <(xdotool getdisplaygeometry)
read -r x y width height < <(geometry "$home")
echo "Work area ${sw}x${sh}, panel $x $y $width $height"
snapshot home
(( (sw-width)/2 == x && (sh-height)/2 == y ))
case "${GPUI_X11_SCALE_FACTOR:-1}" in
    1.5) ((width==687 && height==789));;
    2) ((width==916 && height==1052));;
esac
xdotool key ctrl+1
window_id '^截图 · NekoPix$' >/dev/null
sleep .85
# The frame behind the panel must be completely repainted before capture.
# A correct-sized screenshot can still contain a black window-shaped hole.
press ctrl+a
copy_png desktop-captured
sleep .45
snapshot desktop-after
compare -metric AE "$results/desktop-captured.png" "$results/desktop-after.png" null: 2>"$results/uncovered.diff"
echo 'OK  no stale panel pixels in the frozen desktop'
press ctrl+1 .55
window_id '^截图 · NekoPix$' >/dev/null
drag 141 65 694 387
press a
drag 546 158 398 248
snapshot selected
press 2 .65
pin=$(window_id '^贴图 · NekoPix$')
read -r x y width height < <(geometry "$pin")
echo "Pin $x $y $width $height"
((width == 553 && height == 322))
snapshot pinned
copy_png scaled
[[ $(image_size "$results/scaled.png") == 553x322 ]]
convert "$results/scaled.png" -format '%[fx:p{331,139}.r>.9&&p{331,139}.g<.5]' info: |grep -qx 1
press ctrl+s .6
save=$(window_id '^另存为 · NekoPix$')
snapshot save
press Escape
"$app" settings
prefs=$(window_id '^偏好设置 · NekoPix$')
sleep .55
snapshot settings
xprop -id "$prefs" _NET_WM_STATE |grep -q _NET_WM_STATE_ABOVE
for window in "$prefs";do
    read -r x y width height < <(geometry "$window")
    ((x>=0 && y>=0 && x+width<=sw && y+height<=sh))
done
echo "OK  centered panel, selection, pixel-perfect export and native pin bounds @ ${GPUI_X11_SCALE_FACTOR:-1}"
