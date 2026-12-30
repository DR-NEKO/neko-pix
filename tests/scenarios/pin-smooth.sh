window_id '^NekoPix$' >/dev/null
sleep 1
press Escape .55
xdotool mousemove 22 42
# A synthetic chart with diagonal strokes, a periodic texture and a solid
# perimeter. At exactly 25%, every four source columns cover one pixel.
convert -size 4x1 xc:black -fill white -draw 'point 0,0 point 3,0' "$results/pattern.png"
convert -size 640x392 xc:'#172233' -fill '#ffd442' -draw 'circle 320,196 320,22' \
   -fill '#222222' -draw 'circle 320,196 320,70' \
   -fill none -stroke '#26bea4' -strokewidth 11 -draw 'polyline 160,296 430,78 501,229 584,115' \
   \( -size 96x300 tile:"$results/pattern.png" \) -geometry +24+44 -composite -depth 8 "$results/chart.png"
"$app" pin "$results/chart.png"
pin=$(window_id '^贴图 · NekoPix$')
sleep .8
save_pin(){
    local x y w h
    read -r x y w h < <(xwininfo -id "$pin" |awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{y=$4} /Width:/{w=$2} /Height:/{print x,y,w,$2}')
    w=$((w-2*pin_margin)); h=$((h-2*pin_margin))
    x=$((x+pin_margin)); y=$((y+pin_margin))
    echo "$1 ${w}x$h $x $y"
    snapshot "$1-screen"
    convert "$results/$1-screen.png" -crop "${w}x${h}+$x+$y" +repage "$results/$1.png"
}
save_pin original
xdotool mousemove --window "$pin" 302 200 click --repeat 3 --delay 90 4 sleep .5 mousemove 22 42 sleep .4
save_pin larger
xdotool mousemove --window "$pin" 350 210 click 2 sleep .5 mousemove 22 42 sleep .4
save_pin reset
xdotool mousemove --window "$pin" 305 201 click --repeat 12 --delay 110 5 sleep .55 mousemove 22 42 sleep .4
save_pin wheel
press m .65
save_pin small
read -r w h < <(identify -format '%w %h\n' "$results/small.png")
xdotool mousemove --window "$pin" "$((pin_margin+w/2))" "$((pin_margin+h/2+10))" sleep .35
save_pin hover
compare -metric AE "$results/small.png" "$results/hover.png" null: 2>"$results/hover.diff"
xdotool click 5 sleep .35
save_pin ratio
sleep 1
save_pin settled
xdotool mousemove 22 42 sleep .35
save_pin away
compare -metric AE "$results/settled.png" "$results/away.png" null: 2>"$results/settled.diff"
xdotool mousemove --window "$pin" "$((pin_margin+w/2))" "$((pin_margin+h/2+10))" sleep .15
xdotool click 4 sleep 1.2 mousemove 22 42 sleep .4
save_pin returned
press y 1
save_pin read
xdotool mousemove 22 42 sleep .4
copy_png chart-copy
compare -metric AE "$results/chart.png" "$results/chart-copy.png" null: 2>"$results/chart.diff"
echo 'OK  thumbnail still copies full-resolution original'
for f in original reset; do
    compare -metric AE "$results/chart.png" "$results/$f.png" null: 2>"$results/$f.diff"
done
# Letterboxing is in physical pixels. Check all four edges after each
# wheel operation; do not count the transparent toolbar clearance as image.
for step in larger:852x522 wheel:204x125 small:160x98; do
    file=${step%:*}
    dim=${step#*:}
    read -r w h < <(identify -format '%w %h\n' "$results/$file.png")
    dx=$(((w-${dim%x*})/2))
    dy=$(((h-${dim#*x})/2))
    (( dx>=0 && dy>=0 ))
    convert "$results/$file.png" -crop "$dim+$dx+$dy" +repage "$results/$file-crop.png"
    convert "$results/$file-crop.png" -shave 1x1 -bordercolor '#172233' -border 1 "$results/expected.png"
    compare -metric AE "$results/$file-crop.png" "$results/expected.png" null: 2>"$results/$file.diff"
done
echo 'OK  exact original, wheel up/down, middle reset and all four image edges'
convert "$results/small-crop.png" -crop 20x60+8+16 +repage -format '%[fx:abs(mean-0.5)<0.01&&standard_deviation<0.01]' info: |grep -qx 1
echo 'OK  high frequency strokes average to gray at 25% instead of disappearing'
# After a further wheel step the compact percentage must fit in the
# bottom-left corner, without wrapping into a second line.
case "${GPUI_X11_SCALE_FACTOR:-1}" in
    2) badge=72x32+16+16 ;;
    1.5) badge=54x24+12+12 ;;
    *) badge=36x16+8+8 ;;
esac
convert "$results/ratio.png" -gravity SouthWest -crop "$badge" +repage -colorspace gray -threshold 80% -format '%[fx:mean>0.02&&mean<0.5]' info: |grep -qx 1
echo 'OK  zoom percentage visible at small sizes'
# With the pointer away, no OCR strip or notice should cover any pixels.
compare -metric AE "$results/returned.png" "$results/read.png" null: 2>"$results/action.diff"
echo 'OK  manual OCR leaves no toolbar or error banner on a small pin'
