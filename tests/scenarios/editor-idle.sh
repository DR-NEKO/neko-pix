# Repeated, distinct post-annotation captures under default in-memory history.
window_id '^NekoPix$' >/dev/null
sleep 1
press Escape 1
usage(){
    awk -v n="$1" '/^VmRSS:/ {rss=$2} /^RssAnon:/ {anon=$2} /^VmHWM:/ {peak=$2}
        END {printf "%s %.1f %.1f %.1f\n", n, rss/1024, anon/1024, peak/1024}' "/proc/$pid/status" | tee -a "$results/editor-idle.txt"
}
usage before
for n in {1..6};do
    shot 40,40,1200,700
    press a
    drag 564 175 "$((260+n*32))" 452
    copy_png "edit-$n"
    [[ $(image_size "$results/edit-$n.png") = 1200x700 ]]
    sleep .55
    usage "$n"
done
[[ $(identify -format '%#\n' "$results"/edit-*.png |sort -u |wc -l) = 6 ]]
sleep 2
usage idle
echo 'OK  six distinct annotated images, MiB columns: RSS anonymous peak'
