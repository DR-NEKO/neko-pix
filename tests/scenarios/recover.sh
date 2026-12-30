window_id '^NekoPix$' >/dev/null
sleep 1
"$app" record --rect 270,86,692,290 --fps 24 --edit --no-cursor
bar=$(window_id '^采集 · NekoPix$')
date +%s%3N >"$results/start"
for _ in {1..66};do
    dir=("$XDG_DATA_HOME"/neko-pix/recordings/take-*)
    if [[ -f "${dir[0]}/part000001-000001.mkv" ]];then break;fi
    sleep .25
done
test -s "${dir[0]}/part000001-000000.mkv"
test -f "${dir[0]}/part000001-000001.mkv"
# Deliberately interrupt ONLY this test process on its private test display.
[[ $HOME = "$results/home" && $results == "$PWD"/build/x11.* && $pid =~ ^[0-9]+$ ]]
kill -KILL "$pid"
wait "$pid" 2>/dev/null || true
sleep 1.5
# The encoder must have stopped, even if it was inside an unfinished GOP.
stat -c '%n %s %Y' "${dir[0]}"/part*.mkv >"$results/after"
sleep .7
stat -c '%n %s %Y' "${dir[0]}"/part*.mkv >"$results/later"
cmp "$results/after" "$results/later"
# Simulate an unreadable final part after a power interruption as well.
printf 'truncated' >"${dir[0]}/part000001-999999.mkv"
"$app" recover >>"$results/console.log" 2>&1 &
pid=$!
drafts=$(window_id '^录屏工作台 · NekoPix$')
sleep 1
import -window "$drafts" "$results/drafts.png"
press Return 1
win=$(window_id '^回放与剪辑 · NekoPix$')
sleep .7
import -window "$win" "$results/recovered.png"
[[ -s "${dir[0]}/source.mkv" ]]
# A failed publish keeps the whole project and permits a retry.
printf 'must not be replaced' >"$folder"
press ctrl+s .9
grep -q 'must not be replaced' "$folder"
test -s "${dir[0]}/source.mkv"
import -window "$win" "$results/export-error.png"
mv "$folder" "$results/blocked-file"
press ctrl+s
wait_for_file mp4
ffprobe -v error -show_entries stream=codec_type,codec_name,width,height,duration -of compact "$folder"/*.mp4|tee "$results/verified.txt"
awk -F'duration=' '{if($2+0<5.2)exit 1}' "$results/verified.txt"
echo 'OK  abrupt exit, no runaway recorder, intact completed segments, invalid tail ignored, retry after failed export'
