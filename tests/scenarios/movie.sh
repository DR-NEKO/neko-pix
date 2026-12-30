window_id '^NekoPix$' >/dev/null
sleep .9
"$app" record --rect 270,85,691,471 --fps 24 --edit --no-cursor
window_id '^采集 · NekoPix$' >/dev/null
xdotool sleep 1.8 mousemove 376 482 click 5 sleep .4 click 5 sleep .3 click 5 sleep .4 click 5 sleep 1.2
press F9
cut=$(window_id '^回放与剪辑 · NekoPix$')
sleep 1
grab(){ import -window "$cut" "$results/$1.png"; }
at(){ xdotool mousemove --window "$cut" "$1" "$2" sleep .1 click 1 sleep .35; }
span(){ xdotool mousemove --window "$cut" "$1" 522 mousedown 1 sleep .15 mousemove --window "$cut" "$2" 522 sleep .2 mouseup 1 sleep .45; }
grab review
press space 1.5
grab played
press space
press Home
span 305 494
grab selection
press Delete .6
grab trimmed
project=("$XDG_DATA_HOME"/neko-pix/recordings/take-*)
edits="${project[0]}/edits.json"
cp "$edits" "$results/cut.json"
python3 -c 'import json,sys;data=json.load(open(sys.argv[1]));assert len(data["spans"])==2' "$edits"
press ctrl+z
press ctrl+y
span 112 800
press k .5
grab middle
cp "$edits" "$results/keep.json"
press Escape
sleep .4
"$app" recover
drafts=$(window_id '^录屏工作台 · NekoPix$')
sleep .9
import -window "$drafts" "$results/drafts.png"
press Return
cut=$(window_id '^回放与剪辑 · NekoPix$')
sleep .9
grab restored
cmp "$edits" "$results/keep.json"
at 788 184
grab scaled
press ctrl+s
wait_for_file mp4
press ctrl+c
timeout 4 xclip -selection clipboard -t text/uri-list -o >"$results/file.uri"
grep -q 'file:///.*\.mp4' "$results/file.uri"
ffprobe -v error -show_entries stream=codec_type,width,height,duration,nb_frames -of compact "$folder"/*.mp4 |tee "$results/edited.txt"
grep -q 'video|width=346|height=236' "$results/edited.txt"
at 746 119
press ctrl+s
wait_for_file gif
at 795 119
press ctrl+s
wait_for_file webp
grab animation
for ext in gif webp;do
    frames=$(identify -ping -format '%s\n' "$folder"/*."$ext"|wc -l)
    (( frames>=2 ))
    printf '%s  %s frames\n' "$ext" "$frames"
done
at 46 607
grab confirm
at 877 607
sleep .6
test ! -d "${project[0]}"
ls "$folder"/*.mp4
echo 'OK  replay, cuts, undo, resume draft, resize, export, copy file URI and discard source only'
