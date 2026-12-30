home=$(window_id '^NekoPix$')
sleep 1.3
import -window "$home" "$results/home.png"
# Start with a pin, then add a file, plus a second screenshot from inside the editor.
shot 265,87,363,202
press 2 .9
pin=$(window_id '^贴图 · NekoPix$')
press ctrl+j 1
collage=$(window_id '^拼图 · NekoPix$')
snap(){ sleep .3; import -window "$collage" "$results/$1.png"; }
snap pinned
"$app" collage packaging/neko-pix.png
sleep .7
snap local
press a .75
select_area 720 186 1014 300
snapshot join
press Return .95
snap column
press 2 .48
snap row
copy_png combined
echo "Row $(image_size "$results/combined.png")"
[[ $(image_size "$results/combined.png") == 841x234 ]]
press 3
press shift+Left .32
press shift+Up .32
press r
snap free
press ctrl+z
press ctrl+y
press ctrl+d .75
snap saved
drafts="$XDG_DATA_HOME/neko-pix/collages"
files=("$drafts"/*.npix)
test -s "${files[0]}"
[[ $(stat -c%a "${files[0]}") == 600 ]]
copy_png before
press Escape .85
"$app" collage "${files[0]}"
collage=$(window_id '^拼图 · NekoPix$')
sleep 1.2
snap reopened
printf 'waiting' |xclip -selection clipboard -i >"$results/waiting.log" 2>&1
copy_png after
compare -metric AE "$results/before.png" "$results/after.png" null: 2>"$results/delta"
echo 'OK  pin + local file + fresh selection, row, column, free movement, rotation and lossless draft roundtrip'
press a .8
window_id '^截图 · NekoPix$' >/dev/null
press Escape .9
xwininfo -id "$collage" |grep -q 'Map State: IsViewable'
press ctrl+o
snap drafts
press Escape .7
"$app" capture --rect 254,88,381,206 --private
window_id '^截图 · NekoPix$' >/dev/null
sleep .72
press ctrl+j 1.1
collage=$(window_id '^拼图 · NekoPix$')
press ctrl+d .55
snap denied
test "$(find "$drafts" -name '*.npix' |wc -l)" == 1
press Escape
snap leave
press Escape .3
"$app" quit
sleep .6
snap quitting
kill -0 "$pid"
press Escape .3
press Escape .3
press alt+d .4
echo 'OK  cancelled selection restores the window. Private inputs prevent draft creation'
