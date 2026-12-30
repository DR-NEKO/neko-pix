"""Check channel identity and gain using independent 480 and 960 Hz calibration signals."""
import array
import math
import subprocess
import sys

for i, kind in enumerate(sys.argv[2:]):
    data = subprocess.check_output(["ffmpeg", "-nostdin", "-v", "error", "-ss", "0.65", "-i", sys.argv[1],
        "-map", f"0:a:{i}", "-ac", "1", "-ar", "48000", "-t", "1", "-f", "s16le", "-"])
    samples = array.array("h", data)
    assert len(samples) >= 24000

    def level(freq):
        # Measure in short windows. Device clocks and resamplers may drift.
        step = 2 * math.pi * freq / 48000
        amps = []
        for start in range(0, len(samples)-2399, 2400):
            frame = samples[start:start+2400]
            cos = sum(x*math.cos(step*j) for j, x in enumerate(frame))
            sin = sum(x*math.sin(step*j) for j, x in enumerate(frame))
            amps.append(2*math.hypot(sin, cos)/len(frame))
        return sorted(amps)[len(amps)//2]
    desk, mic = level(480), level(960)
    print(f"{kind}  480 Hz {desk:.1f}  960 Hz {mic:.1f}")
    assert (desk > 300) == (kind in ("desk", "mix", "half"))
    assert (mic > 300) == (kind in ("mic", "mix", "half"))
    if kind == "half":
        assert 0.39 < mic/desk < 0.61
