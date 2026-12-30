source tests/arm-helpers.sh
home=$(wait_arm '^NekoPix$')
wait_pixels "$home" home 'p{236,91}.r<.1&&p{236,91}.g>.36&&p{236,91}.g<.58'
"$app" capture --rect 250,83,600,330
wait_arm '^截图 · NekoPix$' >/dev/null
sleep 4
press s 1
press p .65
click 260 99
click 624 99
click 624 302
click 260 302
press Return 1
press r .7
press 2 .7
drag 694 115 904 280
sleep 1
press 3 .7
drag 390 134 518 196
sleep 2
snapshot combined
press Return 1
snapshot checked
copy_png result
[[ $(image_size "$results/result.png") = 644x203 ]]
convert "$results/result.png" -format '%[fx:p{200,60}.a==0&&p{200,60}.r==0&&p{415,52}.a==0&&p{512,52}.a==1&&p{81,99}.a==1]' info:|grep -qx 1
echo 'OK  ARM compound selection with a transparent hole'
sleep 2
"$app" capture --rect 263,190,638,275
wait_arm '^截图 · NekoPix$' >/dev/null
sleep 4
press shift+b 4
wait_pixels root soft 'p{205,257}.r>.65&&p{205,257}.g>.80&&p{205,257}.b>.76'
press ctrl+shift+s 1
wait_for_file png
files=("$folder"/*.png)
[[ $(image_size "${files[0]}") == 738x375 ]]
convert "${files[0]}" -format '%[fx:p{0,0}.r>.67&&p{0,0}.r<.73&&p{0,0}.b>.79&&p{0,0}.a==1]' info: |grep -qx 1
echo 'OK  ARM full-resolution decorated output with gradient'
