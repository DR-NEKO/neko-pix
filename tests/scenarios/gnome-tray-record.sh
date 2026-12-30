# Actual recording controls, including a panel reload while paused.
source tests/gnome-tray-helpers.sh
window_id '^NekoPix$' >/dev/null
gnome-shell --version
tray enable
tray layout 区域截图 贴图管理 "退出 NekoPix"
"$app" record --rect 270,85,692,290 --fps 12 --no-cursor --encoder cpu
window_id '^采集 · NekoPix$' >/dev/null
tray layout 正在录屏 暂停录屏 停止录屏
sleep 1
tray_open 3
snapshot recording
tray_choose 暂停录屏 停止录屏 正在录屏
tray layout 录屏已暂停 继续录屏 停止录屏
mapfile -t parts < <(find "$XDG_DATA_HOME/neko-pix/recordings" -name 'part*.mkv')
(( ${#parts[@]} == 1 ))
tray disable
sleep .5
tray enable
tray layout 录屏已暂停 继续录屏 停止录屏
sleep .8
tray_open 3
snapshot paused
tray_choose 继续录屏 停止录屏 录屏已暂停
tray layout 正在录屏 暂停录屏 停止录屏
sleep 1
tray_open 3
tray_choose 停止录屏 暂停录屏 正在录屏
wait_for_file mp4
tray layout 区域截图 贴图管理 "退出 NekoPix"
tray_open 3
tray_position 区域截图 贴图管理 "退出 NekoPix"
snapshot restored
press Escape
file=("$folder"/*.mp4)
ffprobe -v error -show_entries stream=codec_type,width,height,avg_frame_rate,duration -of compact "${file[0]}" |tee "$results/record.txt"
grep -q 'video|width=692|height=290|avg_frame_rate=' "$results/record.txt"
# Concatenated Matroska segments round timestamps to milliseconds.
awk -F'avg_frame_rate=' '{split($2,r,"/"); if (r[2]+0 <= 0 || r[1]/r[2]<11.95 || r[1]/r[2]>12.05)exit 1}' "$results/record.txt"
awk -F'duration=' '{if($2+0<1.6)exit 1}' "$results/record.txt"
echo 'OK  GNOME tray pause, extension reload, resume, stop and return to usual menu'
