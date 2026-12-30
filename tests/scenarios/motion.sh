if [[ $suite == arm-* ]]; then
    source tests/arm-helpers.sh
    home=$(wait_arm '^NekoPix$')
    wait_pixels "$home" home 'p{236,91}.r<.1&&p{236,91}.g>.36&&p{236,91}.g<.58'
    settle=3
    keywait=.9
else
    window_id '^NekoPix$' >/dev/null
    sleep 1.1
    settle=.95
    keywait=.3
fi
# FFmpeg creates three independent test frames, no desktop capture needed.
mkdir -p "$results/motion"
for ext in gif webp apng; do
    dest="$results/motion/Frame test.$ext"
    args=()
    case $ext in
        webp) args=(-c:v libwebp_anim -loop 0 -lossless 1);;
        apng) args=(-f apng -plays 0);;
    esac
    ffmpeg -nostdin -v error -filter_complex_threads 1 \
        -f lavfi -i 'color=red:size=420x210:r=4:d=0.25' \
        -f lavfi -i 'color=lime:size=420x210:r=4:d=0.25' \
        -f lavfi -i 'color=blue:size=420x210:r=4:d=0.25' \
        -filter_complex '[0:v][1:v][2:v]concat=n=3:v=1:a=0,settb=1/4,setpts=N[out]' \
        -map '[out]' -threads 1 "${args[@]}" "$dest"
    "$app" pin "$dest"
    pin=$(window_id '^贴图 · NekoPix$')
    xdotool mousemove --window "$pin" 120 109
    sleep "$settle"
    pixel(){
        for _ in {1..32}; do
            import -window "$pin" "$results/$ext-$1.png"
            if convert "$results/$ext-$1.png" -format "%[fx:p{210,90}.$2>.70]" info: |grep -qx 1;then return;fi
            sleep .12
        done
        return 1
    }
    pixel playing-red r
    pixel playing-blue b
    press Home "$keywait"
    pixel home r
    press Left "$keywait"
    pixel last b
    press Right "$keywait"
    pixel first r
    press Right "$keywait"
    pixel second g
    sleep .85
    pixel still g
    press Up "$keywait"
    press Up "$keywait"
    xdotool mousemove --window "$pin" 211 97 sleep .6
    import -window "$pin" "$results/$ext-2x.png"
    press ctrl+shift+s "$keywait"
    for _ in {1..110};do
        files=("$folder"/*.png)
        if [[ -s ${files[0]} ]];then break;fi
        sleep .2
    done
    mv "${files[0]}" "$results/$ext-green.png"
    [[ $(image_size "$results/$ext-green.png") == 420x210 ]]
    convert "$results/$ext-green.png" -format '%[fx:p{0,0}.g>.74&&p{419,209}.g>.74]' info:|grep -qx 1
    press k "$keywait"
    pixel resumed b
    press Escape "$settle"
    echo "OK  $ext playback, paused frame, both wrap directions, speed control, still PNG and resume"
done
