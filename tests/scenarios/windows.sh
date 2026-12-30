window_id '^NekoPix$' >/dev/null
sleep 1
for name in Aside Cover;do
    id=$(awk -v wanted="$name" '$1==wanted{print $2}' "$results/fixture.log")
    xdotool windowmap "$id" windowraise "$id"
done
sleep .4
"$app" capture
window_id '^截图 · NekoPix$' >/dev/null
sleep .65
press s
press w
click 600 383
snapshot omitBoth
click 337 238
xdotool mousemove 810 256
snapshot plusOne
press Return
snapshot result
copy_png visible
[[ $(image_size "$results/visible.png") = 1280x800 ]]
convert "$results/visible.png" -format '%[fx:p{339,249}.a==1&&p{339,249}.r<.18&&p{339,249}.b>.6&&p{826,249}.a==0&&p{964,249}.a==1]' info:|grep -qx 1
echo 'OK  selected the visible part of a window, restored one popup, left another transparent'
