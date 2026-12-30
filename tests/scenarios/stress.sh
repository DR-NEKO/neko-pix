# Isolated Xvfb only. Requires libxcb-res0 to count resources owned by this PID.
window_id '^NekoPix$' >/dev/null
sleep .85
press Escape .7
python3 tests/stress.py "$pid" "$results"
