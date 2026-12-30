# Import pixels from ordinary X11 clients, including multi-target GTK owners.
window_id '^NekoPix$' >/dev/null
sleep .8
press Escape .6
convert -size 232x154 xc:none -fill '#0aac96' -draw 'rectangle 32,20 206,132' \
    -fill '#db535380' -draw 'rectangle 12,25 27,85' -depth 8 "PNG32:$results/shape.png"
convert "$results/shape.png" -background white -alpha remove -alpha off -quality 95 "$results/shape.jpg"
convert "$results/shape.png" -background white -alpha remove -alpha off "BMP3:$results/shape.bmp"
convert "$results/shape.png" -define webp:lossless=true "$results/shape.webp"
convert "$results/shape.png" -depth 8 -compress None "$results/shape.tiff"
convert -delay 25 "$results/shape.png" -size 232x154 xc:red -loop 0 "$results/shape.gif"
publish(){
    xclip -selection clipboard -target "$1" -in "$2" >>"$results/xclip.log" 2>&1
    sleep .12
}
gtk_owner(){
    python3 tests/clipboard-formats-owner.py "$1" >"$results/$1.log" 2>&1 &
    provider=$!
    for _ in {1..80};do
        if grep -qx ready "$results/$1.log";then return;fi
        kill -0 "$provider" || break
        sleep .1
    done
    cat "$results/$1.log"
    return 1
}
pin_clip(){
    "$app" pin
    window_id '^贴图 · NekoPix$' >/dev/null
    sleep .55
}
check_shape(){
    local copy="$results/$1-copy.png"
    pin_clip
    copy_png "$1-copy"
    [[ $(image_size "$copy") == 232x154 ]]
    convert "$copy" -format '%[fx:p{110,80}.g>.55&&p{110,80}.r<.2&&p{110,80}.b>.4]' info: | grep -qx 1
    if [[ "$2" == alpha ]];then
        convert "$copy" -format '%[fx:p{1,1}.a==0&&p{15,40}.a>.47&&p{15,40}.a<.53]' info: | grep -qx 1
    fi
    press Escape .45
    echo "OK  $1 pin and PNG roundtrip"
}
for type in png jpeg bmp webp gif tiff;do
    ext=$type
    if [[ "$type" == jpeg ]];then ext=jpg;fi
    publish "image/$type" "$results/shape.$ext"
    case "$type" in
        png|webp|tiff) check_shape "$type" alpha ;;
        *) check_shape "$type" opaque ;;
    esac
done
check_shape own alpha
gtk_owner mixed
check_shape preferred alpha
grep -qx image/png "$results/mixed.log"
if grep -qx image/jpeg "$results/mixed.log";then
    echo 'Requested JPEG when an alpha-preserving PNG was available' >&2
    exit 1
fi
gtk_owner bad
check_shape fallback opaque
grep -qx image/png "$results/bad.log"
grep -qx image/jpeg "$results/bad.log"
gtk_owner wrong
pin_clip
press ctrl+shift+c
wait_text wrong 'Text from GTK'
press Escape .45
printf '<p><b>Rich fallback</b></p>' | xclip -t text/html -selection clipboard -i >>"$results/xclip.log" 2>&1
pin_clip
press ctrl+shift+c
wait_text rich 'Rich fallback'
press Escape .45
printf 'file://%s/shape.png\r\n' "$results" | xclip -t text/uri-list -selection clipboard -i >>"$results/xclip.log" 2>&1
check_shape file alpha
echo 'OK  advertised target order, mismatched owner, rich text and local file'
# Larger than the 16 MiB maximum X11 request even with BIG-REQUESTS.
convert -size 3072x2048 xc:'#0aac96' "BMP3:$results/large.bmp"
xclip -selection clipboard -target image/bmp -verbose -in "$results/large.bmp" >"$results/incr.log" 2>&1 &
sleep .4
pin_clip
copy_png large
[[ $(image_size "$results/large.png") == 3072x2048 ]]
press Escape .45
echo "OK  large BMP transfer ($(stat -c %s "$results/large.bmp") bytes)"
gtk_owner delay
start=$(date +%s%N)
"$app" pin
window_id '^NekoPix$' >/dev/null
elapsed=$(( ($(date +%s%N)-start) / 1000000 ))
grep -qx image/png "$results/delay.log"
(( elapsed < 2500 ))
snapshot timeout
press Escape .5
echo "OK  slow selection owner returned control after $elapsed ms"
"$app" collage
window_id '^拼图 · NekoPix$' >/dev/null
sleep .6
publish image/jpeg "$results/shape.jpg"
press ctrl+v .65
publish image/webp "$results/shape.webp"
press ctrl+v .65
copy_png collage
[[ $(image_size "$results/collage.png") == 264x352 ]]
press ctrl+d .55
press Escape .4
echo 'OK  JPEG and WebP pasted into one collage'
