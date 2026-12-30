# The application and both media binaries run in AArch64 userspace.
source tests/arm-helpers.sh
home=$(wait_arm '^NekoPix$')
wait_pixels "$home" home 'p{236,91}.r<.1&&p{236,91}.g>.36&&p{236,91}.g<.58'
"$app" media check >"$results/engines.log"
"$app" record --rect 270,86,321,161 --no-cursor --fps 12 --edit
bar=$(wait_arm '^采集 · NekoPix$')
wait_part(){
    for _ in {1..310};do
        kill -0 "$pid"
        if find "$XDG_DATA_HOME" -name "part$1-*.mkv" -print |grep -q mkv;then return;fi
        sleep .6
    done
    import -window "$bar" "$results/timeout.png"
    return 1
}
# Under emulation the control window maps before even the first preflight.
wait_part 000001
sleep 3
import -window "$bar" "$results/bar.png"
"$app" pause
for _ in {1..50};do
    if find "$XDG_DATA_HOME" -name "part000001-*.mkv" -size +1k -print |grep -q mkv;then break;fi
    sleep .5
done
sleep 2
import -window "$bar" "$results/paused.png"
"$app" resume
wait_part 000002
sleep 3
"$app" stop
cut=$(wait_arm '^回放与剪辑 · NekoPix$')
wait_pixels "$cut" movie 'p{880,598}.r<.1&&p{880,598}.g>.36&&p{880,598}.g<.58'
sleep 2
xdotool mousemove --window "$cut" 278 525 mousedown 1 sleep .5 mousemove --window "$cut" 510 525 sleep .6 mouseup 1 sleep 1 key Delete sleep 4
import -window "$cut" "$results/trimmed.png"
edits=$(find "$XDG_DATA_HOME" -name edits.json -print -quit)
cat "$edits"
python3 -c 'import sys,json;assert len(json.load(open(sys.argv[1]))["spans"])==2' "$edits"
press ctrl+s 1.3
for _ in {1..180};do
    if compgen -G "$folder/*.mp4" >/dev/null;then break;fi
    sleep .6
done
wait_for_file mp4
ffprobe -v error -show_entries stream=codec_name,width,height,duration,nb_frames -of compact "$folder"/*.mp4|tee "$results/video.txt"
grep -q 'codec_name=h264|width=322|height=162' "$results/video.txt"
awk -F'nb_frames=' '{if($2+0<8)exit 1}' "$results/video.txt"
echo 'OK  ARM64 UI, x11grab, pause/resume, cut, H.264 export and probe'
