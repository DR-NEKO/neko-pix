window_id '^NekoPix$' >/dev/null
sleep .8
press Escape .6
shot 263,79,928,644
press ctrl+p .9
dialog=$(window_id '^另存为 · NekoPix$')
sleep .5
import -window "$dialog" "$results/fallback.png"
press Return .7
wait_for_file pdf
set -- "$folder"/*.pdf
[[ $(head -c 5 "$1") == %PDF- ]]
echo 'OK  unavailable system previewer offers an explicit PDF save, no implicit export'
