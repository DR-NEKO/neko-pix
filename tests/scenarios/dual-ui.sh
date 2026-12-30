# The simulated desktop is two 640x800 monitors. Most of this selection
# is on the right, so the dimension editor must not straddle the seam.
window_id '^NekoPix$' >/dev/null
sleep 1
press Escape .6
xrandr --listactivemonitors | grep -q '^Monitors: 2'
shot 580,120,550,390
xdotool mousemove 920 214
snapshot before
press d .6
snapshot dimensions
for name in before dimensions;do
    convert "$results/$name.png" -crop 610x800+0+0 +repage "$results/$name-left.png"
done
compare -metric AE "$results/before-left.png" "$results/dimensions-left.png" null: 2>"$results/left.diff"
convert "$results/dimensions.png" -format '%[fx:p{1138,299}.r>.91&&p{1138,299}.g>.91]' info: |grep -qx 1
press Escape
copy_png seam
[[ $(image_size "$results/seam.png") == 550x390 ]]
echo 'OK  dimension form stays on the larger side of the selection and keeps both monitors in the crop'
