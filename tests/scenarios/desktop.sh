window_id '^NekoPix$' >/dev/null
sleep 1
press Escape .6
export PATH="$(dirname "$app"):$PATH"
handler=packaging/neko-pix-pin.desktop
if command -v desktop-file-validate >/dev/null;then
    desktop-file-validate "$handler" packaging/neko-pix.desktop
fi
first="$HOME/图 A # 1.png"
second="$HOME/-second '甲' & 45%.png"
cp packaging/neko-pix.png "$first"
cp docs/screenshots/v5/soft-out.png "$second"
[[ ! -e "$XDG_CONFIG_HOME/mimeapps.list" ]]
gio launch "$handler" "$first" "$second"
pin_count(){
    xwininfo -root -tree |awk -F'"' '$2=="贴图 · NekoPix"{n++} END{print n+0}'
}
for _ in {1..52};do [[ $(pin_count) == 2 ]] && break;sleep .24;done
[[ $(pin_count) == 2 ]]
sleep .9
snapshot opened
for i in 1 2; do
    pin=$(window_id '^贴图 · NekoPix$')
    xdotool windowactivate --sync "$pin"
    press ctrl+shift+c .3
    xclip -selection clipboard -o -t UTF8_STRING >"$results/p$i"
    press Escape .4
done
cat "$results/p1" "$results/p2" |grep -Fq "$first"
cat "$results/p1" "$results/p2" |grep -Fq "$second"
[[ $(pin_count) == 0 ]]
script="$XDG_DATA_HOME/nautilus/scripts/NekoPix 贴图"
"$app" desktop status |grep -q '未启用'
"$app" desktop enable
"$app" desktop enable
test -x "$script"
[[ $(stat -c %a "$script") == 700 ]]
name='--notes $(echo nope).txt'
printf 'text\n' >"$HOME/$name"
(cd "$HOME" && "$script" "$name" '图 A # 1.png')
for _ in {1..52};do [[ $(pin_count) == 2 ]] && break;sleep .24;done
[[ $(pin_count) == 2 ]]
sleep .8
snapshot script
for i in 3 4;do
    pin=$(window_id '^贴图 · NekoPix$')
    xdotool windowactivate --sync "$pin"
    press ctrl+shift+c .4
    xclip -selection clipboard -o -t UTF8_STRING >"$results/p$i"
    press Escape .4
done
cat "$results/p3" "$results/p4" |grep -Fq "$HOME/$name"
cat "$results/p3" "$results/p4" |grep -Fq "$first"
"$app" desktop disable
[[ ! -f $script && ! -e "$XDG_CONFIG_HOME/mimeapps.list" ]]
printf '%s' preserve >"$script"
if "$app" desktop enable || "$app" desktop disable;then exit 1;fi
[[ $(cat "$script") == preserve ]]
mv "$script" "$results/existing-script"
"$app" settings
prefs=$(window_id '^偏好设置 · NekoPix$')
sleep .8
import -window "$prefs" "$results/settings.png"
xdotool mousemove --window "$prefs" 684 452 click 1 sleep .3
press ctrl+s .8
[[ -x "$script" ]]
"$app" settings
prefs=$(window_id '^偏好设置 · NekoPix$')
sleep .8
import -window "$prefs" "$results/enabled.png"
xdotool mousemove --window "$prefs" 684 452 click 1 sleep .3
press ctrl+s .8
[[ ! -e "$script" ]]
echo 'OK  GIO desktop entry and optional Nautilus script, multiple local paths and name collisions'
