window_id '^NekoPix$' >/dev/null
sleep 1.2
"$app" collage packaging/neko-pix.png packaging/neko-pix.png packaging/neko-pix.png packaging/neko-pix.png
dialog=$(window_id '^拼图 · NekoPix$')
sleep 1.2
snap(){ import -window "$dialog" "$results/$1.png"; }
snap column
press 2
press Tab
snap first
press shift+Tab
snap last
press ctrl+l .4
snap path
printf '%s' "$PWD/packaging/neko-pix.png" |xclip -selection clipboard -i >"$results/path.log" 2>&1
press ctrl+v
press Return .6
snap added
copy_png composed
[[ $(image_size "$results/composed.png") == 720x160 ]]
press ctrl+d .9
press Escape .5
echo 'OK  small viewport, five pieces, focused selection tracking, manual path and lossless export'
