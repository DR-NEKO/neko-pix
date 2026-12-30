window_id '^NekoPix$' >/dev/null
sleep 1
press Escape .6
find_preview(){
    for _ in {1..110};do
        visible=$(xdotool search --onlyvisible --class '[Ee]vince' 2>/dev/null|tail -1 || :)
        if [[ -n $visible ]];then
            xdotool getwindowname "$visible"
            xdotool getwindowgeometry "$visible"
            sleep 1.4
            import -window "$visible" "$results/$1.png"
            if [[ $1 == from-pin ]] && xprop -id "$pin" _NET_WM_STATE |grep -q '_NET_WM_STATE_ABOVE';then
                echo 'Pin obscures preview'
                return 1
            fi
            xdotool windowactivate "$visible"
            press alt+F4 .7
            return
        fi
        sleep .3
    done
    xwininfo -root -tree|grep -i -E '"[^"]+?"' | head -16 || :
    return 1
}
shot 250,86,912,388
press ctrl+p 1.3
find_preview previewer
"$app" pin packaging/neko-pix.png
pin=$(window_id '^贴图 · NekoPix$')
sleep 1
xdotool windowactivate --sync "$pin"
press ctrl+p 1.3
find_preview from-pin
sleep .6
xprop -id "$pin" _NET_WM_STATE |grep -q '_NET_WM_STATE_ABOVE'
[[ ! -d "$folder" || -z $(find "$folder" -name '*.pdf' -print -quit) ]]
echo 'OK  GNOME print preview opened from region and pin, no job submitted'
