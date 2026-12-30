window_id '^NekoPix$' >/dev/null
sleep 1
shot 270,86,692,290
press shift+g
studio=$(window_id '^录屏工作台 · NekoPix$')
sleep 1
import -window "$studio" "$results/studio.png"
xdotool mousemove --window "$studio" 150 76 click 1 sleep .4
import -window "$studio" "$results/camera.png"
xdotool mousemove --window "$studio" 164 134 click 1 sleep .3
import -window "$studio" "$results/nodevice.png"
press Escape
"$app" record
studio=$(window_id '^录屏工作台 · NekoPix$')
sleep .8
import -window "$studio" "$results/whole.png"
press Escape
