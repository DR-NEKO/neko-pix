window_id '^NekoPix$' >/dev/null
sleep 1
"$app" record --rect 270,85,691,289 --fps 24 --no-cursor
bar=$(window_id '^采集 · NekoPix$')
sleep 1.8
snapshot recording
press F8 1.3
snapshot paused
mapfile -t parts < <(find "$XDG_DATA_HOME/neko-pix/recordings" -name 'part*.mkv')
(( ${#parts[@]}==1 ))
ffprobe -v error -show_entries stream=codec_type,width,height,avg_frame_rate -of compact "${parts[0]}" |tee "$results/first.txt"
grep -q 'video|width=692|height=290|avg_frame_rate=24/1' "$results/first.txt"
sleep 2
press F8 1.8
press F9
wait_for_file mp4
snapshot done
video=("$folder"/*.mp4)
test "$(stat -c %a "${video[0]}")" = 600
ffprobe -v error -show_entries stream=codec_type,width,height,avg_frame_rate,nb_frames,duration -of compact "${video[0]}" |tee "$results/video.txt"
[[ $(wc -l <"$results/video.txt") == 1 ]]
awk -F'duration=' '{if ($2+0<2.1||$2+0>5.5)exit 1}' "$results/video.txt"
test -z "$(find "$XDG_DATA_HOME/neko-pix/recordings" -name 'project.json')"
echo 'OK  two independent captures, one fast MP4, 24 fps and odd padding, pause omitted'
# Confirm neither a CLI nor accidental click discards live recordings.
"$app" record --rect 270,85,691,289 --fps 12
sleep .4
bar=$(window_id '^采集 · NekoPix$')
sleep 1.4
"$app" restart
sleep 1
snapshot restart
test -n "$(find "$XDG_DATA_HOME/neko-pix/recordings" -name 'part*.mkv')"
xdotool mousemove --window "$bar" 432 27 click 1 sleep 1.4
"$app" discard
sleep 1
snapshot discard
xdotool mousemove --window "$bar" 432 27 click 1 sleep .6
test -z "$(find "$XDG_DATA_HOME/neko-pix/recordings" -name 'project.json')"
echo 'OK  restart and discard require an explicit confirmation'
