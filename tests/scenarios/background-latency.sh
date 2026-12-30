# Autostart path with no prior GPU window.
sleep .8
python3 tests/latency.py "$pid" "$results"
echo 'OK  background hotkey and clipboard with no prior windows'
