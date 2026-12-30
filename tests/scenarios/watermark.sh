window_id '^NekoPix$' >/dev/null
sleep 1
shot
copy_png clean
shot
press shift+w
xdotool type 'NekoPix 2048'
snapshot form
press Return .8
snapshot stamped
press ctrl+z .5
copy_png undone
compare -metric AE "$results/clean.png" "$results/undone.png" null: 2>"$results/undo.txt"
shot
press shift+w
xdotool type 'NekoPix 2048'
press Return .8
copy_png text-mark
diff=$(compare -metric AE "$results/clean.png" "$results/text-mark.png" null: 2>&1 || true)
((diff>300))
echo 'OK  text watermark and pixel-exact undo'
shot
press shift+w
click 640 324
xdotool type "$PWD/packaging/neko-pix.png"
press Return .9
snapshot stamped-image
press a
drag 546 158 398 248
copy_png image-mark
convert "$results/image-mark.png" -format '%[fx:p{218,119}.r>.9&&p{218,119}.g<.5]' info: |grep -qx 1
diff=$(compare -metric AE "$results/clean.png" "$results/image-mark.png" null: 2>&1 || true)
((diff>10000))
echo "OK  image watermark, independent subsequent arrow style"
