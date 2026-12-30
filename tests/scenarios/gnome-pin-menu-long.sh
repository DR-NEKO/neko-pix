# The fixed footer must remain accessible even if all visible rows scroll.
window_id '^NekoPix$' >/dev/null
sleep .85
"$app" quit
wait "$pid"
mkdir -p "$XDG_CONFIG_HOME/neko-pix"
cat >"$XDG_CONFIG_HOME/neko-pix/options.json" <<'JSON'
{"pin_menu_compact":true,"pin_menu_items":["pen","pin","lock","save","ocr","select-text","scan","print","flip","flip-v","through","rotate","private","copy"]}
JSON
"$app" >>"$results/console.log" 2>&1 &
pid=$!
window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .55
shot 710,392,460,280
press 2 .9
pin=$(window_id '^贴图 · NekoPix$')
copy_png source
xdotool mousemove --window "$pin" 399 201 sleep .1 click 3
menu=$(window_id '^贴图操作 · NekoPix$')
sleep .48
eval "$(xdotool getwindowgeometry --shell "$menu")"
(( X>=0 && Y>=0 && X+WIDTH<=1280 && Y+HEIGHT<=800 ))
snapshot long
xdotool mousemove --window "$menu" 87 116 click --repeat 8 --delay 60 5 sleep .4
snapshot scrolled
xdotool mousemove --window "$menu" 95 "$((HEIGHT-30))" sleep .16 click 1 sleep .6
old=$WIDTH
eval "$(xdotool getwindowgeometry --shell "$menu")"
(( WIDTH>old && X>=0 && Y>=0 && X+WIDTH<=1280 && Y+HEIGHT<=800 ))
snapshot expanded
press Left .5
printf reset | xclip -selection clipboard -i >"$results/marker.log" 2>&1
xdotool key --delay 95 Up Up
snapshot last
press Return .55
timeout 4 xclip -selection clipboard -o -t image/png >"$results/copy.png"
compare -metric AE "$results/source.png" "$results/copy.png" null: 2>"$results/copy.diff"
echo 'OK  long menu scroll, fixed footer, expanded bounds and last command'
