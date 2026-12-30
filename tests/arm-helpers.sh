# QEMU software rasterization is considerably slower than native rendering.
wait_arm(){
    for attempt in {1..720}; do
        if grep -q '^录屏  ' "$results/console.log";then tail -4 "$results/console.log" >&2; return 1;fi
        if ! kill -0 "$pid" 2>/dev/null;then tail -20 "$results/console.log" >&2;return 1;fi
        id=$(xwininfo -root -tree 2>/dev/null |awk -F'"' -v pattern="$1" '$2 ~ pattern {print $1;exit}' || true)
        id=$(awk '{print $1}' <<<"$id")
        if [[ -n "$id" ]] && xwininfo -id "$id" 2>/dev/null |grep -q 'Map State: IsViewable';then echo "$id";return;fi
        if (( attempt%25 == 0 ));then
            ps -p "$pid" -o time,nlwp,stat,%cpu,rss >>"$results/status.log"
            xwininfo -root -tree |grep NekoPix >>"$results/status.log" || true
        fi
        sleep .4
    done
    return 1
}
# Mapping precedes the first software-rendered frame by over a minute
# under emulation. Synchronize on teal artwork before sending real events.
wait_pixels(){
    for attempt in {1..120};do
        kill -0 "$pid"
        import -window "$1" "$results/$2.png" || continue
        if convert "$results/$2.png" -format "%[fx:$3]" info: |grep -qx 1;then return;fi
        sleep 2
    done
    return 1
}
