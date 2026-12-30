window_id '^NekoPix$' >/dev/null
sleep 1
"$app" record --rect 270,86,692,390 --fps 24 --mic --system --edit --setup
studio=$(window_id '^录屏工作台 · NekoPix$')
sleep 1
import -window "$studio" "$results/options.png"
press Return
bar=$(window_id '^采集 · NekoPix$')
sleep 4
press F9
cut=$(window_id '^回放与剪辑 · NekoPix$')
sleep 1.1
grab(){ import -window "$cut" "$results/$1.png"; }
tap(){ xdotool mousemove --window "$cut" "$1" "$2" sleep .1 click 1 sleep .28; }
grab audio
press space 1.1
pactl list sink-inputs short >"$results/playing.txt"
(( $(wc -l <"$results/playing.txt")>=3 ))
grab playing
press space
press Home
tap 794 304
tap 794 304
grab gain
press ctrl+s
wait_for_file mp4
video=("$folder"/*.mp4)
python3 tests/probe-tones.py "${video[0]}" half
tap 825 305
grab muted
press ctrl+s
sleep 1.4
second=$(find "$folder" -name '*.mp4' ! -name "$(basename "${video[0]}")" -print -quit)
python3 tests/probe-tones.py "$second" desk
echo 'OK  review gains and single-track mute, measured on AAC export'
