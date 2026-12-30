window_id '^NekoPix$' >/dev/null
sleep .95
shot 260,85,390,210
press 2 .7
first=$(window_id '^贴图 · NekoPix$')
shot 715,118,265,143
press 2 .75
"$app" pins
lib=$(window_id '^贴图与历史 · NekoPix$')
sleep .5
import -window "$lib" "$results/manage.png"
press ctrl+a
import -window "$lib" "$results/batch.png"
before=$(xdotool getwindowgeometry --shell "$first"|sed -n 's/^X=//p')
press Right
after=$(xdotool getwindowgeometry --shell "$first"|sed -n 's/^X=//p')
[[ $after -eq $((before+16)) ]]
press ctrl+s .95
[[ $(find "$folder" -name '*.png'|wc -l) -eq 2 ]]
press 2
sleep .4
import -window "$lib" "$results/captures.png"
press 3
import -window "$lib" "$results/areas.png"
press Escape
xdotool windowactivate --sync "$first"
press Escape .55
"$app" history
lib=$(window_id '^贴图与历史 · NekoPix$')
sleep .45
press 4 .55
import -window "$lib" "$results/closed.png"
echo 'OK  two real pins, multi-select, move as group and save both'
