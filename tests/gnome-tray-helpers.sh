# Exercise Ubuntu AppIndicators in the isolated GNOME X11 smoke desktop.
tray() { timeout 20 python3 tests/gnome-tray.py "$@"; }
read -r width height < <(xdotool getdisplaygeometry)
tray_position(){
    local x y w h label
    tray find "$@" >"$results/tray-positions"
    while read -r x y w h label; do
        if ((x<0||y<0||x+w>width||y+h>height));then
            echo "Off-screen entry $label ($x,$y $w x $h)" >&2
            return 1
        fi
        if [[ "$label" == "$1" ]];then
            geometry="${w}x${h}+$x+$y"
            tx=$((x+w/2))
            ty=$((y+h/2))
        fi
    done <"$results/tray-positions"
}
tray_open(){
    tray_position NekoPix
    xdotool mousemove "$tx" "$ty" sleep .15 click "$1" sleep .5
}
tray_choose(){
    tray_position "$@"
    click "$tx" "$ty"
}
