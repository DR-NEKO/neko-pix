window_id '^NekoPix$' >/dev/null
sleep 1
press Escape .65
export PATH="$(dirname "$app"):$PATH"
export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS" GSETTINGS_BACKEND=memory GIO_USE_VFS=local
"$app" desktop enable
dir="$HOME/Notes"
mkdir -p "$dir"
cp docs/screenshots/v5/soft-out.png "$dir/图 A 一.png"
cp packaging/neko-pix.png "$dir/图 B 二.png"
nautilus --new-window "$dir" >"$results/nautilus.log" 2>&1 &
fm=$!
win=$(window_id 'Notes')
sleep 1.8
xdotool windowactivate "$win" sleep .7
xdotool mousemove --window "$win" 476 126 sleep .2 click 1 sleep .4
press ctrl+a .44
snapshot files
xdotool click 3 sleep .6
snapshot context
press s .45
snapshot script
press Right .4
snapshot submenu
if nautilus --version 2>/dev/null |grep -qE '[[:space:]](4[3-9]|[5-9][0-9])\.';then
    # GTK 4 replaces the menu with a subpage whose header owns focus.
    xdotool mousemove --window "$win" 531 182 sleep .25 click 1 sleep .9
else
    press Return .85
fi
count(){
    xwininfo -root -tree|awk -F'"' '$2=="贴图 · NekoPix"{n++} END{print n+0}'
}
for _ in {1..45};do [[ $(count) == 2 ]] && break;sleep .2;done
[[ $(count) == 2 ]]
sleep 1
snapshot pinned
for i in 1 2;do
    pin=$(window_id '^贴图 · NekoPix$')
    xdotool windowactivate "$pin" sleep .25
    press ctrl+shift+c .35
    timeout 4 xclip -o -selection clipboard -t UTF8_STRING >"$results/item$i"
    press Escape .4
done
cat "$results/item1" "$results/item2" |grep -Fq "$dir/图 A 一.png"
cat "$results/item1" "$results/item2" |grep -Fq "$dir/图 B 二.png"
"$app" desktop disable
kill "$fm" 2>/dev/null || :
echo 'OK  Nautilus context menu pins both selected pictures with their original paths'
