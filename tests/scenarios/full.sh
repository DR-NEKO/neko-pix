window_id '^NekoPix$' >/dev/null
sleep 1
"$app" record --screen --fps 12 --no-cursor --encoder cpu
bar=$(window_id '^采集 · NekoPix$')
sleep .4
snapshot countdown
sleep 3.6
xwininfo -id "$bar" |grep 'Map State: IsUnMapped'
import -window root "$results/live.png"
sleep 1.1
press F8 1
xwininfo -id "$bar" |grep 'Map State: IsViewable'
snapshot pause
press F8 1.7
xwininfo -id "$bar" |grep 'Map State: IsUnMapped'
press F9
wait_for_file mp4
video=("$folder"/*.mp4)
ffprobe -v error -show_entries stream=codec_type,width,height,duration,nb_frames -of compact "${video[0]}" |tee "$results/full.txt"
grep -q 'video|width=1280|height=800' "$results/full.txt"
ffmpeg -nostdin -v error -i "${video[0]}" -frames:v 1 "$results/first.png"
ffmpeg -nostdin -v error -sseof -0.18 -i "${video[0]}" -frames:v 1 "$results/last.png"
# Check the exact area previously occupied by both the countdown and the
# pause strip. The underlying page is static and cursor capture is off.
for name in first last;do
    ffmpeg -nostdin -i "$results/live.png" -i "$results/$name.png" -filter_complex '[0:v]crop=460:56:410:728,format=gray[a];[1:v]crop=460:56:410:728,format=gray[b];[a][b]ssim' -f null - >"$results/$name.log" 2>&1
    grep 'SSIM Y:' "$results/$name.log"|awk -F'SSIM Y:' '{print $2; if($2+0<.975)exit 1}'
done
echo 'OK  Fullscreen hides the controls across pause, verified on decoded frames'
