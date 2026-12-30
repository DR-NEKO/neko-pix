# Compare the native GUI process with default, in-memory history enabled.
# Copy two distinct 1200x700 regions alternately, keeping both images well
# below the default 24-entry and 144 MiB limits even without pixel sharing.
window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .55
xdotool mousemove 12 788
snapshot desktop
offsets=(20 64)
for offset in "${offsets[@]}"; do
    convert "$results/desktop.png" -crop "1200x700+$offset+$offset" +repage "$results/ref-$offset.png"
    [[ $(image_size "$results/ref-$offset.png") = 1200x700 ]]
done
[[ $(identify -format '%#' "$results/ref-20.png") != "$(identify -format '%#' "$results/ref-64.png")" ]]

history_memory(){
    awk -v n="$1" '/^VmRSS:/ {rss=$2} /^RssAnon:/ {anon=$2} /^VmHWM:/ {peak=$2}
        END {printf "%s %.1f %.1f %.1f\n",n,rss/1024,anon/1024,peak/1024}' "/proc/$pid/status" | tee -a "$results/history-memory.txt"
}
history_memory 0
for n in {1..20}; do
    offset=${offsets[(n-1)%2]}
    shot "$offset,$offset,1200,700"
    copy_png "capture-$n"
    [[ $(image_size "$results/capture-$n.png") = 1200x700 ]]
    compare -metric AE "$results/ref-$offset.png" "$results/capture-$n.png" null: 2>"$results/$n.diff"
    history_memory "$n"
done
sleep 3
history_memory idle
echo 'OK  20 alternating captures match both desktop crops, MiB columns: RSS anonymous peak'
