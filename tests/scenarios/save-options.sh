# Exercise the native GPUI folder picker with a real empty, hidden and Unicode
# folder, then inspect the exported files independently of the application's UI.
window_id '^NekoPix$' >/dev/null
sleep 1
read -r sw sh < <(xdotool getdisplaygeometry)
scale=$(awk -v factor="${GPUI_X11_SCALE_FACTOR:-1}" 'BEGIN {print int(factor*100+0.5)}')
width=$(( (582*scale+50)/100 ))
height=$(( (586*scale+50)/100 ))
left=$(( (sw-width)/2 ))
top=$(( (sh-height)/2 ))
save_at(){ click "$((left+($1*scale+50)/100))" "$((top+($2*scale+50)/100))"; }
dialog_shot(){
    import -window root -crop "${width}x${height}+${left}+${top}" "$results/$1.png"
}
wait_saved(){
    for _ in {1..100}; do
        if [[ -s $1 ]]; then sleep .35; return; fi
        sleep .2
    done
    echo "Missing output $1" >&2
    return 1
}
check_selection() {
    press ctrl+c
    timeout 4 xclip -selection clipboard -t UTF8_STRING -o > "$results/$1.txt"
    cmp "$results/$1.txt" <(printf '%s' "$2")
}
album="$HOME/Desktop/01 相册"
work="$HOME/Pictures/工作"
mkdir -p "$album/记录" "$HOME/Desktop/.private" "$work"
mkdir -p "$HOME/Desktop/02 设计稿" "$HOME/Desktop/03 项目截图" "$HOME/Desktop/工作文档"
printf original > "$album/report.jpg"
shot
press ctrl+s .5
snapshot png
dialog_shot lossless-form
xdotool key ctrl+a type 'report'
save_at 510 195
snapshot missing
[[ ! -d $folder ]]
press alt+Home
snapshot home
save_at 196 78
snapshot desktop
dialog_shot picker
press ctrl+h
snapshot hidden
press ctrl+h
press Down
press Return .6
snapshot album
press ctrl+Return
check_selection location '~/Desktop/01 相册'
snapshot chosen
save_at 135 240
snapshot jpeg
save_at 76 285
check_selection light 70
snapshot light
for invalid in 0 101; do
    press alt+q
    xdotool type "$invalid"
    press Return
    snapshot "invalid-$invalid"
    window_id '^截图 · NekoPix$' >/dev/null
    [[ ! -e "$album/report (1).jpg" ]]
done
press alt+q
xdotool type '80'
save_at 68 396
press shift+Return .9
snapshot estimate
dialog_shot jpeg-form
[[ ! -e "$album/report (1).jpg" ]]
press Return .8
out="$album/report (1).jpg"
wait_saved "$out"
[[ $(cat "$album/report.jpg") == original ]]
[[ $(image_size "$out") == 478x192 ]]
[[ $(identify -format '%Q' "$out") == 80 ]]
echo 'OK  JPEG quality preset, invalid bounds, custom 80, half size and collision protection'
shot 270,87,260,74
press ctrl+s
xdotool key ctrl+a type 'preview'
press ctrl+l
save_at 124 78
snapshot pictures
press End
press Return .5
snapshot work
press BackSpace .45
snapshot parent
press End
press Return .5
save_at 512 551
check_selection final-folder '~/Pictures/工作'
save_at 443 240
snapshot avif
press alt+q
xdotool type '1'
press shift+Return .8
snapshot avif-low
press alt+q
xdotool type '100'
press ctrl+s
wait_saved "$work/preview.avif"
head -c 16 "$work/preview.avif" |grep -aq 'ftypavif'
echo 'OK  picture folder, keyboard parent, pointer confirm, AVIF endpoints and real AVIF output'
shot
press ctrl+s
xdotool key ctrl+a type 'archive'
press ctrl+l
save_at 196 78
press Escape
check_selection cancelled '~/Pictures/NekoPix'
press Return
wait_saved "$folder/archive.png"
[[ $(image_size "$folder/archive.png") == 956x383 ]]
echo 'OK  folder picker cancel preserves location, PNG lossless original size'
shot 270,87,260,74
press ctrl+s
xdotool key ctrl+a type 'note'
press ctrl+l
save_at 196 78
save_at 156 170
press ctrl+shift+n
xdotool type '..'
press Return
snapshot bad-child
press Escape
save_at 47 551
xdotool type 'new album'
snapshot create-folder
press Return .5
press ctrl+Return
check_selection pending '~/Desktop/01 相册/new album'
[[ ! -e "$album/new album" ]]
press Return
wait_saved "$album/new album/note.png"
[[ $(image_size "$album/new album/note.png") == 260x74 ]]
echo 'OK  pointer navigation, invalid child rejected and folder created only on save'
"$app" pin "$folder/archive.png"
pin=$(window_id '^贴图 · NekoPix$')
xdotool windowactivate "$pin" sleep .6
press ctrl+s .8
dialog=$(window_id '^另存为 · NekoPix$')
xdotool windowactivate "$dialog" windowsize "$dialog" "$((340*scale/100))" "$((360*scale/100))" sleep .7
import -window "$dialog" "$results/small.png"
press ctrl+l .6
import -window "$dialog" "$results/small-picker.png"
xdotool windowsize "$dialog" "$((300*scale/100))" "$((245*scale/100))" sleep .5
press ctrl+shift+n
import -window "$dialog" "$results/minimum-new.png"
press Escape
import -window "$dialog" "$results/minimum-picker.png"
press Escape
press shift+Tab
xdotool key ctrl+a type 'small'
press Tab
press Tab
xdotool key ctrl+a type '320'
press shift+Return .9
import -window "$dialog" "$results/small-estimate.png"
press Return
wait_saved "$folder/small.png"
[[ $(image_size "$folder/small.png") == 320x128 ]]
echo 'OK  standalone form at 340x360 and 300x245, keyboard navigation and linked dimensions'
