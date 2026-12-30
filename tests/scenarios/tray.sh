window_id '^NekoPix$' >/dev/null
sleep 1
timeout 7 python3 tests/tray-host.py "$results" >"$results/tray.log" 2>&1 || { cat "$results/tray.log"; exit 1; }
window_id '^贴图与历史 · NekoPix$' >/dev/null
press Escape
# The host was disconnected. Restart it and expect another registration.
timeout 7 python3 tests/tray-host.py "$results" >>"$results/tray.log" 2>&1
window_id '^贴图与历史 · NekoPix$' >/dev/null
grep -q '贴图管理' "$results/tray.txt"
echo 'OK  late tray registration, pixmaps, menu, action and host restart'
