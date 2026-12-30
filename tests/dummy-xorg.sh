#!/usr/bin/env bash
# Private virtual outputs. Do not change an existing desktop or open a TCP port.
set -euo pipefail
: "${results:?}"
: "${XORG_BIN:=/usr/lib/xorg/Xorg}"
: "${XORG_MODULES:=/usr/lib/xorg/modules}"
for _ in {1..32};do
    n=$((350+RANDOM%400))
    if [[ ! -e /tmp/.X$n-lock && ! -e /tmp/.X11-unix/X$n ]];then
        display=:$n
        break
    fi
done
export DISPLAY=${display:?no private X display available} XAUTHORITY="$results/Xauthority"
touch "$XAUTHORITY"
chmod 600 "$XAUTHORITY"
xauth -f "$XAUTHORITY" add "$DISPLAY" . "$(od -vAn -N16 -tx1 /dev/urandom |tr -d ' \n')"
"$XORG_BIN" "$DISPLAY" -config "$PWD/tests/dummy-xorg.conf" -logfile "$results/xorg.log" \
    -noreset -sharevts -novtswitch -nolisten tcp -modulepath "$XORG_MODULES" -auth "$XAUTHORITY" \
    >"$results/xorg-console.log" 2>&1 </dev/null &
pid=$!
trap 'kill "$pid" 2>/dev/null || :; wait "$pid" || :' EXIT
for _ in {1..36};do
    kill -0 "$pid" || { tail -14 "$results/xorg-console.log";exit 1; }
    if xrandr -q >"$results/current" 2>/dev/null;then break;fi
    sleep .2
done
kill -0 "$pid" && grep -q '^DUMMY0 connected' "$results/current" || exit 1
xrandr --addmode DUMMY1 640x800
xrandr --output DUMMY0 --primary --mode 640x800 --pos 0x0 --output DUMMY1 --mode 640x800 --right-of DUMMY0
"$@"
