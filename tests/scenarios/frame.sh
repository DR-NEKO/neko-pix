window_id '^NekoPix$' >/dev/null
sleep 1.1
shot 263,190,638,275
press shift+b 1.5
snapshot soft
press 4 .9
snapshot night
press ctrl+z 1
press ctrl+b
snapshot favorite
press ctrl+s .8
snapshot save
press Escape
press ctrl+c 1.5
timeout 6 xclip -o -selection clipboard -t image/png >"$results/soft-out.png"
[[ $(image_size "$results/soft-out.png") == 738x375 ]]
convert "$results/soft-out.png" -format '%[fx:p{0,0}.r>.67&&p{0,0}.r<.73&&p{0,0}.b>.79&&p{0,0}.a==1]' info: |grep -qx 1
shot 263,190,638,275
press shift+b .8
press 1
press 5 .9
press ctrl+shift+s .7
wait_for_file png
files=("$folder"/*.png)
compare -metric AE "$results/soft-out.png" "${files[0]}" null: 2>"$results/diff"
echo 'OK  preview, undo, saved preset and identical clipboard / quick save pixels'
