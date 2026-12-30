# A minimum tool area must not inflate the source image. For long pins,
# inspect real 1-pixel details beyond the 8192 px overview texture.
window_id '^NekoPix$' >/dev/null
field=$(window_id '^Fieldnote')
read -r sw sh < <(xdotool getdisplaygeometry)
sleep .8
read_pin(){
    read -r x y width height < <(xwininfo -id "$pin" | awk '
        /Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{y=$4}
        /Width:/{w=$2} /Height:/{h=$2} END{print x,y,w,h}')
}
open_image(){
    xdotool mousemove 34 55
    "$app" pin "$results/$1.png"
    pin=$(window_id '^贴图 · NekoPix$')
    sleep .8
    read_pin
}
native_view(){
    press 1 .55
    for _ in {1..50}; do
        read_pin
        if [[ $width == "$1" ]] && (( height == sh*9/10 )); then
            printf 'Native pin %sx%s at %s %s\n' "$width" "$height" "$x" "$y"
            (( (x-(sw-width)/2)**2 <= 4 && (y-(sh-height)/2)**2 <= 4 ))
            return
        fi
        sleep .2
    done
    echo "Expected a $1 px wide pin, got ${width}x$height" >&2
    return 1
}
shape(){
    xdotool mousemove 34 55 sleep .35
    xwininfo -shape -id "$pin" >"$results/$1.shape"
    grep 'Window shape extents:' "$results/$1.shape"
}
no_hover(){
    xdotool mousemove 24 28 sleep .4
    import -window "$pin" "$results/$1.png"
}
convert -size 24x24 xc:'#db3c29' "$results/tiny.png"
open_image tiny
shape tiny
grep -q '24x24+' "$results/tiny.shape"
mx=$((x+width/2+5))
my=$((y+height/2+6))
xdotool mousemove "$mx" "$my" sleep .25 click --repeat 5 --delay 105 4 sleep .4
shape larger
grep -q '39x39+' "$results/larger.shape"
read_pin
(( (mx-x-width/2-8)**2 <= 4 && (my-y-height/2-10)**2 <= 4 ))
xdotool mousemove "$mx" "$my" sleep .25 click 2 sleep .5
shape restored
grep -q '24x24+' "$results/restored.shape"
copy_png icon
[[ $(image_size "$results/icon.png") == 24x24 ]]
press Escape .4
echo 'OK  tiny source pixels, cursor anchor, wheel zoom and middle-button reset'

# At 304 px a ten-icon bar would wrap its close button onto the image.
convert -size 304x96 xc:'#db3c29' "$results/narrow.png"
open_image narrow
xdotool mousemove --window "$pin" 102 73 sleep .35
import -window "$pin" "$results/narrow-hover.png"
convert "$results/narrow-hover.png" -format '%[fx:p{283,54}.r>.78&&p{283,54}.g<.3]' info: | grep -qx 1
xdotool mousemove --window "$pin" 286 18 click 1 sleep .45
if xwininfo -id "$pin" >/dev/null 2>&1; then echo 'Close icon left the top row'; exit 1; fi
echo 'OK  compact pin strip stays on one row and the close icon is reachable'

read -r left top < <(xwininfo -id "$field" |awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x,$4}')
shot "$((left+262)),$((top+74)),498,146"
press Return .6
timeout 4 xclip -o -selection clipboard -t image/png >"$results/words.png"
convert -size 498x9600 xc:'#f1f5f9' "$results/words.png" -geometry +0+4727 -composite \
    -fill '#ff0000' -draw 'rectangle 400,4905 460,4905' \
    -fill '#00ff00' -draw 'rectangle 400,4906 460,4906' "$results/long.png"
open_image long
native_view 498
before="$x $y"
stripe(){
    local line=$((height/2+105+$2))
    convert "$results/$1.png" -format "%[fx:p{420,$line}.r>.96&&p{420,$line}.g<.04&&p{420,$((line+1))}.g>.96&&p{420,$((line+1))}.r<.04]" info: |grep -qx 1
}
no_hover first
stripe first 0
# Force panning while pointing at the text itself, preserving the window.
xdotool mousemove "$((x+25))" "$((y+height/2-39))" keydown Shift mousedown 1 sleep .18 \
    mousemove "$((x+25))" "$((y+height/2-172))" sleep .18 mouseup 1 keyup Shift sleep .45
read_pin
[[ "$x $y" == "$before" ]]
no_hover moved
stripe moved -133
# A slow encode must not satisfy the clipboard wait with the earlier
# 498x146 fixture. copy_png waits for a new PNG target after this marker.
printf 'waiting for full-size image' | xclip -selection clipboard -i >"$results/marker.log" 2>&1
copy_png long_export
[[ $(image_size "$results/long_export.png") == 498x9600 ]]
compare -metric AE "$results/long.png" "$results/long_export.png" null: 2>"$results/zoom-diff.txt"
echo 'OK  long image pans at native resolution, 1 px stripes preserved and export remains complete'
line=$((height/2-172))
# Native OCR of a 9600 px strip can take several seconds in a debug build.
# Until it is ready, a horizontal drag cannot move this vertical strip.
for _ in {1..36}; do
    xdotool mousemove --window "$pin" 15 "$line" mousedown 1 sleep .14 \
        mousemove --window "$pin" 323 "$line" sleep .16 mouseup 1 sleep .25
    import -window "$pin" "$results/selected.png"
    # The text selection paints a teal rectangle behind the word "Edge".
    if convert "$results/selected.png" -crop "82x20+14+$((line-8))" \
        -format '%[fx:mean.g-mean.r>.10]' info: | grep -qx 1; then
        break
    fi
    sleep .25
done
press ctrl+c
wait_text selected 'Edge Station 2048'
press Escape .55
echo 'OK  text remains selectable in the panned viewport'

convert -size 300x2400 xc:none -fill '#19a88a' -draw 'rectangle 20,1080 259,1319' "$results/alpha.png"
open_image alpha
native_view 300
shape alpha
grep -q "240x240+20+$((height/2-120))" "$results/alpha.shape"
drag "$((x+136))" "$((y+height/2))" "$((x+136))" "$((y+height/2-78))"
shape alpha-moved
grep -q "240x240+20+$((height/2-198))" "$results/alpha-moved.shape"
press Escape .45
echo 'OK  alpha outline follows the panned pixels'
