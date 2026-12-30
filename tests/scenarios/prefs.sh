home=$(window_id '^NekoPix$')
sleep .88
import -window "$home" "$results/home.png"
shot
press a
drag 546 158 398 248
copy_png light
"$app" show
home=$(window_id '^NekoPix$')
sleep .65
"$app" settings
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .6
pclick(){ xdotool mousemove --window "$pref" "$1" "$2" sleep .12 click 1 sleep .36; }
pref_shot(){ import -window "$pref" "$results/$1.png"; }
pref_shot general
for pane in keys tools files privacy appearance backup; do
    case "$pane" in
       keys) y=126 ;; tools) y=165 ;; files) y=205 ;; privacy) y=247 ;; appearance) y=288 ;; backup) y=329 ;;
    esac
    pclick 72 "$y"
    pref_shot "$pane"
done
# Rebinding to an occupied action must produce a warning, then a valid
# replacement should deactivate the old key without affecting text entry.
pclick 75 126
pclick 661 389
press b
pref_shot conflict
pclick 661 389
press w
pref_shot rebound
pclick 82 86
pclick 687 371
pclick 77 288
pclick 688 134
press ctrl+s .6
import -window "$home" "$results/after.png"
config="$XDG_CONFIG_HOME/neko-pix/options.json"
grep -q '"theme": "Dark"' "$config"
grep -q '"editor.arrow": "w"' "$config"
grep -q 'X-NekoPix-Autostart=true' "$XDG_CONFIG_HOME/autostart/neko-pix.desktop"
"$app" settings
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .5
pref_shot after-settings
pclick 687 371
press ctrl+s .6
[[ ! -e "$XDG_CONFIG_HOME/autostart/neko-pix.desktop" ]]
shot
press w
drag 546 158 398 248
snapshot themed
copy_png result
compare -metric AE "$results/light.png" "$results/result.png" null: 2>"$results/theme-diff.txt"
echo 'OK  hotkey remap, autostart on/off in temporary HOME and pixel-identical dark/light exports'
echo 'OK  preference panel navigation and theme'
