# Only inspect the strip above the buttons. The hover background itself
# changes immediately and should not count as a visible tooltip.
window_id '^NekoPix$' >/dev/null
sleep .8
press Escape .4
import -window root -crop 956x383+254+85 +repage "$results/expected.png"
shot
hint_strip(){
    import -window root -crop 354x42+920+432 +repage "$results/$1.png"
}
xdotool mousemove 580 320 sleep .22
hint_strip before
xdotool mousemove 1186 504 sleep .06
hint_strip early
sleep .45
hint_strip copy
xdotool mousemove 1103 504 sleep .20
hint_strip next
xdotool mousemove 580 320 sleep .42
hint_strip left
for name in early left; do
    compare -metric AE "$results/before.png" "$results/$name.png" null: 2>"$results/$name-diff"
done
for name in copy next; do
    if compare -metric AE "$results/before.png" "$results/$name.png" null: 2>"$results/$name-diff"; then
        echo "Missing toolbar hint in $name" >&2
        exit 1
    fi
done
if compare -metric AE "$results/copy.png" "$results/next.png" null: 2>"$results/switch-diff"; then
    echo "Previous toolbar hint did not change" >&2
    exit 1
fi
xdotool mousemove 1186 504 sleep .52
snapshot tooltip
copy_png exported
[[ $(image_size "$results/exported.png") == 956x383 ]]
compare -metric AE "$results/expected.png" "$results/exported.png" null: 2>"$results/export-diff"
echo 'OK  delayed tool hints, rapid switching, dismissal and clean Ctrl+C export'
