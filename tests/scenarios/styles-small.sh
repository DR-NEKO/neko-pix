# Run with X11_SIZE=640x480. The selection touches the bottom edge, so
# both the toolbar and the wrapped palette must stay above the image.
window_id '^NekoPix$' >/dev/null
press Escape .4
shot 18,210,386,255
press b
snapshot compact-shape
click 56 58
click 121 89
xdotool mousemove 240 347
snapshot compact-rounded
drag 96 280 311 405
copy_png compact
[[ $(image_size "$results/compact.png") == 386x255 ]]
convert "$results/compact.png" -crop '130x8+117+66' +repage \
    -fx 'r==54/255&&g==136/255&&b==252/255?1:0' -format '%[fx:mean>.1]' info: | grep -qx 1
echo 'OK  two-row toolbar and wrapped style controls stay above the selection'
