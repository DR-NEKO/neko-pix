window_id '^NekoPix$' >/dev/null
sleep 1
"$app" media check >"$results/devices.txt"
grep -q desk.monitor "$results/devices.txt"
grep -q '麦克风  mic ' "$results/devices.txt"
"$app" record --rect 270,86,692,290 --fps 24 --mic --system
bar=$(window_id '^采集 · NekoPix$')
sleep 4
snapshot dual
"$app" pause
sleep 1.6
snapshot paused
parts=("$XDG_DATA_HOME"/neko-pix/recordings/*/part*.mkv)
source="${parts[0]}"
ffprobe -v error -show_entries stream=codec_type,codec_name,start_time:format=duration -of compact "$source"|tee "$results/first.txt"
[[ $(grep -c 'codec_type=audio' "$results/first.txt") = 2 ]]
cp "$source" "$results/pause.mkv"
"$app" resume
sleep 3
"$app" pause
sleep 1
cp "$XDG_DATA_HOME"/neko-pix/recordings/*/part*.mkv "$results/"
"$app" stop
wait_for_file mp4
video=("$folder"/*.mp4)
ffprobe -v error -show_entries stream=codec_type,codec_name,start_time,duration -of compact "${video[0]}" |tee "$results/quick.txt"
grep -q codec_name=aac "$results/quick.txt"
[[ $(grep -c 'codec_type=audio' "$results/quick.txt") = 1 ]]
python3 tests/probe-tones.py "$results/pause.mkv" desk mic
python3 tests/probe-tones.py "${video[0]}" mix
awk -F'duration=' 'NR==1 {v=$2+0} NR==2 {a=$2+0; if(v<4.2||v>8.5||a-v>.15||v-a>.15)exit 1}' "$results/quick.txt"
echo 'OK  two independent input tracks and one mixed AAC track'
