if [[ $suite == arm-* ]];then
    source tests/arm-helpers.sh
    home=$(wait_arm '^NekoPix$')
    wait_pixels "$home" home 'p{236,91}.r<.1&&p{236,91}.g>.36&&p{236,91}.g<.58'
    waittime=3
else
    home=$(window_id '^NekoPix$')
    source tests/arm-helpers.sh
    wait_pixels "$home" home 'p{236,91}.r<.1&&p{236,91}.g>.36&&p{236,91}.g<.58'
    waittime=.8
fi
import -window "$home" "$results/home.png"
expr='\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}'
"$app" formula "$expr" --out "$results/raster.png"
"$app" formula "$expr"
dialog=$(window_id '^公式贴图 · NekoPix$')
sleep "$waittime"
snap(){ import -window "$dialog" "$results/$1.png"; }
snap integral
press ctrl+shift+c "$waittime"
wait_text latex "$expr"
press ctrl+alt+c "$waittime"
timeout 5 xclip -o -selection clipboard -t image/png >"$results/rendered.png"
compare -metric AE "$results/raster.png" "$results/rendered.png" null: 2>"$results/delta"
press ctrl+Return "$waittime"
pin=$(window_id '^贴图 · NekoPix$')
xdotool mousemove 60 60 sleep .4
snapshot pin
copy_png pinned
compare -metric AE "$results/raster.png" "$results/pinned.png" null: 2>"$results/pindelta"
press ctrl+shift+c .45
wait_text source "$expr"
press Escape .65
echo "OK  formula, transparent PNG $(image_size "$results/pinned.png"), exact UI, CLI and pin output. Copied LaTeX verbatim."
"$app" formula
dialog=$(window_id '^公式贴图 · NekoPix$')
sleep "$waittime"
replace_input(){
    printf '%s' "$1" | xclip -selection clipboard -i >"$results/paste.log" 2>&1
    xdotool key ctrl+a ctrl+v sleep "$waittime"
}
replace_input '\frac{a}{'
snap invalid
press ctrl+Return "$waittime"
if xwininfo -root -tree | grep -F '"贴图 · NekoPix"' >/dev/null;then exit 1;fi
xwininfo -id "$dialog" >/dev/null
replace_input 'x=\frac{-b\pm\sqrt{b^2-4ac}}{2a}'
snap correction
press ctrl+Return "$waittime"
pin=$(window_id '^贴图 · NekoPix$')
copy_png quadratic
[[ $(image_size "$results/quadratic.png") != $(image_size "$results/pinned.png") ]]
convert "$results/quadratic.png" -format '%[fx:p{0,0}.a==0]' info: |grep -qx 1
echo 'OK  invalid expression stays editable, corrected expression replaces prior preview'
