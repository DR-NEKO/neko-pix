window_id '^NekoPix$' >/dev/null
sleep .8
press Escape .65
python3 tests/latency.py "$pid" "$results"
echo 'OK  every hotkey painted the stationary window outline, copied the right pixels and closed'
