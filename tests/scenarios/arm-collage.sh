source tests/arm-helpers.sh
home=$(wait_arm '^NekoPix$')
wait_pixels "$home" home 'p{236,91}.r<.1&&p{236,91}.g>.36&&p{236,91}.g<.58'
"$app" collage docs/screenshots/v5/soft-out.png packaging/neko-pix.png
dialog=$(wait_arm '^拼图 · NekoPix$')
snap(){ import -window "$dialog" "$results/$1.png"; }
painted='p{823,494}.r<.18&&p{823,494}.g>.32&&p{973,632}.g>.33&&p{973,632}.r<.2'
wait_pixels "$dialog" initial "$painted"
press 2 1.5
snap row
copy_png two
[[ $(image_size "$results/two.png") == 910x407 ]]
press 3 .65
press shift+Left .65
press shift+Up .65
press r .8
press ctrl+d 1
for _ in {1..50};do
    if compgen -G "$XDG_DATA_HOME/neko-pix/collages/*.npix" >/dev/null;then break;fi
    sleep .25
done
sleep .6
snap layered
drafts=("$XDG_DATA_HOME"/neko-pix/collages/*.npix)
test -s "${drafts[0]}"
printf 'waiting'|xclip -selection clipboard -i >"$results/xclip1.log" 2>&1
copy_png before
[[ $(image_size "$results/before.png") == 900x407 ]]
press Escape 1
"$app" collage "${drafts[0]}"
dialog=$(wait_arm '^拼图 · NekoPix$')
wait_pixels "$dialog" recovered "$painted"
snap recovered
printf 'waiting'|xclip -selection clipboard -i >"$results/xclip2.log" 2>&1
copy_png after
compare -metric AE "$results/before.png" "$results/after.png" null: 2>"$results/ae"
echo 'OK  collage horizontal, free adjustment, rotate, save, reopen and copy'
