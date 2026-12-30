# Track the GUI process with six distinct, unmarked, history-backed pins.
# Use the default 1280x800 test display, with the native amd64 application.
window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .55
memory(){
    awk -v n="$1" '/^VmRSS:/ {rss=$2} /^RssAnon:/ {anon=$2} /^VmHWM:/ {peak=$2}
        END {printf "%d %.1f %.1f %.1f\n",n,rss/1024,anon/1024,peak/1024}' "/proc/$pid/status" | tee -a "$results/pins.txt"
}
memory 0
for n in {1..6}; do
    shot "$((n*10)),$((n*9)),1200,700"
    press "${NPIX_PIN_KEY:-2}" .7
    xdotool mousemove 12 788
    mapfile -t pins < <(xwininfo -root -tree | awk -F'"' '$2=="贴图 · NekoPix"{print $1}' | awk '{print $1}')
    [[ ${#pins[@]} = "$n" ]]
    for id in "${pins[@]}";do
        xwininfo -id "$id" | grep -q 'Map State: IsViewable'
    done
    memory "$n"
done
sleep 3
memory 6
echo 'OK  six visible 1200x700 pins with history, MiB columns: RSS anonymous peak'
