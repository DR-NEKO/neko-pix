# Confirm the transient delay and its shortcut hint can be reset in one click.
home=$(window_id '^NekoPix$')
sleep 1
xdotool mousemove --window "$home" 12 50 sleep .25
import -window "$home" "$results/default.png"
xdotool mousemove --window "$home" 48 174 click 1 sleep .3 mousemove --window "$home" 12 50 sleep .3
import -window "$home" "$results/delay.png"
[[ $(identify -format '%#' "$results/default.png") != "$(identify -format '%#' "$results/delay.png")" ]]
xdotool mousemove --window "$home" 48 174 click 3 sleep .3 mousemove --window "$home" 12 50 sleep .3
import -window "$home" "$results/reset.png"
compare -metric AE "$results/default.png" "$results/reset.png" null: 2>"$results/reset.diff"
echo 'OK  right-click cancels delay and restores the default shortcut hint'
# The next capture should see the underlying window, even after a very fast hide.
xdotool key Escape key ctrl+1
window_id '^截图 · NekoPix$' >/dev/null
sleep .55
press ctrl+a
copy_png captured
sleep .6
snapshot desktop
compare -metric AE "$results/captured.png" "$results/desktop.png" null: 2>"$results/desktop.diff"
echo 'OK  Esc immediately followed by Ctrl+1 leaves no stale panel rectangle'
