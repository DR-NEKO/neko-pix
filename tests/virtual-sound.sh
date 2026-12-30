# Run only against an isolated PulseAudio server and test-tone generators.
sound_setup() {
    local modules=()
    if [[ -n ${PULSE_MODULES:-} ]]; then modules=(-p "$PULSE_MODULES"); fi
    export PULSE_SERVER="unix:$XDG_RUNTIME_DIR/sound.sock"
    pulseaudio -n --daemonize=no --exit-idle-time=-1 --use-pid-file=no --disable-shm \
        "${modules[@]}" --load="module-native-protocol-unix socket=$XDG_RUNTIME_DIR/sound.sock" \
        --load="module-null-sink sink_name=desk rate=48000 sink_properties=device.description=Desktop" \
        --load="module-null-sink sink_name=input rate=48000 sink_properties=device.description=USB" \
        --load="module-remap-source master=input.monitor source_name=mic source_properties=device.description=Microphone" \
        --load="module-null-sink sink_name=output rate=48000" >"$results/sound.log" 2>&1 &
    sound_pid=$!
    for _ in {1..50};do
        if pactl info >/dev/null 2>&1;then break;fi
        sleep .1
    done
    pactl set-default-sink desk
    pactl set-default-source mic
    pactl -f json list sources >"$results/sources.json"
    tone_pids=()
    for pair in 480:desk 960:input;do
        ffmpeg -nostdin -loglevel error -f lavfi -i "sine=frequency=${pair%:*}:sample_rate=48000" -ac 2 -f pulse -buffer_duration 50 -device "${pair#*:}" test >"$results/${pair#*:}.log" 2>&1 &
        tone_pids+=($!)
    done
    sleep .8
    for tone in "${tone_pids[@]}";do kill -0 "$tone";done
}
sound_cleanup() {
    if [[ -n ${sound_pid:-} ]];then
        kill "${tone_pids[@]}" "$sound_pid" 2>/dev/null || true
        wait "${tone_pids[@]}" "$sound_pid" 2>/dev/null || true
    fi
}
