# A minimal toolbar with two commands moved out of More. Verify that the
# main button and its alias survive a restart and still export the same crop.
window_id '^NekoPix$' >/dev/null
sleep .8
"$app" quit
wait "$pid"
mkdir -p "$XDG_CONFIG_HOME/neko-pix"
echo '{"visible_tools":1,"output_tools":["size","save"],"labels":{"editor.save":"FastPNG"}}' >"$XDG_CONFIG_HOME/neko-pix/options.json"
"$app" >>"$results/console.log" 2>&1 &
pid=$!
window_id '^NekoPix$' >/dev/null
sleep .85
press Escape .6
xdotool mousemove 42 63
shot
click 1103 503
snapshot extra
press Escape .45
click 1150 503
snapshot dimensions
press Escape .45
xdotool mousemove 1186 503 sleep .7
snapshot custom
click 1186 503
wait_for_file png
[[ $(image_size "$folder"/*.png) == 956x383 ]]
echo 'OK  two custom action buttons, compact tool list and direct quick save'
