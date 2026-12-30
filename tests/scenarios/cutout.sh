window_id '^NekoPix$' >/dev/null
sleep 1.2
shot 250,83,600,330
press s
press p
click 260 99
click 624 99
click 624 302
click 260 302
press Return
press r
press 2
drag 694 115 904 280
press 3
drag 390 134 518 196
snapshot combined
press ctrl+z
press ctrl+y
press Return
snapshot checker
press a
drag 315 272 453 144
press 2 .64
window_id '^贴图 · NekoPix$' >/dev/null
copy_png result
[[ $(image_size "$results/result.png") = 644x203 ]]
# The arrow crosses a hole. Even if compositing added a stroke there,
# hidden pixels must be transparent black in the actual clipboard PNG.
convert "$results/result.png" -format '%[fx:p{200,60}.a==0&&p{200,60}.r==0&&p{415,52}.a==0&&p{512,52}.a==1&&p{81,99}.a==1]' info:|grep -qx 1
press Escape
echo 'OK  polygon, rectangle union, cut hole, undo/redo and flattened transparent pin'
"$app" capture
window_id '^截图 · NekoPix$' >/dev/null
sleep .8
press s
xdotool mousemove 250 229 mousedown 1 sleep .1 mousemove 435 99 sleep .1 mousemove 657 229 sleep .1 mousemove 436 349 sleep .1 mousemove 253 230 sleep .1 mouseup 1 sleep .4
snapshot lasso
press Return
press s
press r
press 2
drag 897 185 996 313
press Escape
copy_png diamond
[[ $(image_size "$results/diamond.png") = 407x250 ]]
convert "$results/diamond.png" -format '%[fx:p{4,7}.a==0&&p{160,134}.a==1]' info: |grep -qx 1
echo 'OK  freehand, cancelled mask edit leaves previous contour intact'
shot 255,84,484,245
xdotool mousemove 391 201 sleep .2
press shift+i
wait_text position '391, 201'
echo 'OK  precise coordinate copy'
