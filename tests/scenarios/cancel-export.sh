window_id '^NekoPix$' >/dev/null
sleep .7
# Exercise cancellation at a deterministic point even on fast CPUs by pacing
# the real GIF encoder at the source rate. Only this temporary HOME sees it.
media="$XDG_DATA_HOME/neko-pix/media/current/usr/bin"
mkdir -p "$media"
ln -s "$(command -v ffprobe)" "$media/ffprobe"
cat >"$media/ffmpeg" <<'SLOW'
#!/usr/bin/env bash
if [[ ${!#} == *.gif ]];then
    exec ffmpeg -re "$@"
fi
exec ffmpeg "$@"
SLOW
chmod +x "$media/ffmpeg"
"$app" record --rect 270,86,692,290 --edit --fps 24 --no-cursor
window_id '^采集 · NekoPix$' >/dev/null
sleep 4
press F9
cut=$(window_id '^回放与剪辑 · NekoPix$')
sleep .9
xdotool mousemove --window "$cut" 745 119 click 1 sleep .3
press ctrl+s 1
import -window "$cut" "$results/exporting.png"
xdotool mousemove --window "$cut" 877 608 click 1 sleep .6
import -window "$cut" "$results/cancelled.png"
test -z "$(find "$folder" -mindepth 1)"
test -s "$(find "$XDG_DATA_HOME" -name source.mkv -print -quit)"
xdotool mousemove --window "$cut" 694 119 click 1 sleep .3
press ctrl+s
wait_for_file mp4
echo 'OK  cancellation leaves no partial export and preserves a usable source'
