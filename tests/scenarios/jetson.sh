# Require actual Jetson NVENC, no software fallback in this scenario.
[[ -c /dev/v4l2-nvenc || -c /dev/nvhost-msenc ]]
window_id '^NekoPix$' >/dev/null
sleep 1.2
"$app" record --rect 270,86,692,290 --fps 30 --no-cursor --encoder jetson
bar=$(window_id '^采集 · NekoPix$')
sleep 2
snapshot recording
for _ in {1..40};do
    project=("$XDG_DATA_HOME"/neko-pix/recordings/take-*)
    [[ -e "${project[0]}/part000001-000001.mkv" ]] && break
    sleep .25
done
cp "${project[0]}/project.json" "$results/manifest.json"
grep -q '"hardware":true' "$results/manifest.json"
test -e "${project[0]}/part000001-000001.mkv"
sleep .8
press F8 1.4
snapshot pause
ls -l "${project[0]}"/part*.mkv
press F8 2.2
press F9
wait_for_file mp4
video=("$folder"/*.mp4)
ffprobe -v error -count_frames -show_entries stream=codec_type,codec_name,width,height,duration,nb_read_frames -of compact "${video[0]}"|tee "$results/output.txt"
grep -q 'codec_name=h264|codec_type=video|width=692|height=290' "$results/output.txt"
awk -F'duration=' '{if($2+0<7.5||$2+0>13.5)exit 1}' "$results/output.txt"
ffmpeg -nostdin -v error -i "${video[0]}" -frames:v 1 "$results/decoded.png"
ffmpeg -nostdin -i "$results/recording.png" -i "$results/decoded.png" -filter_complex '[0:v]crop=692:290:270:86,format=gray[a];[1:v]format=gray[b];[a][b]ssim' -f null - >"$results/ssim.log" 2>&1
grep 'SSIM Y:' "$results/ssim.log"|awk -F'SSIM Y:' '{print $2; if($2+0<.975)exit 1}'
echo 'OK  Jetson native hardware encoder, timed segments, pause/resume, MP4 and decoded selected pixels'
