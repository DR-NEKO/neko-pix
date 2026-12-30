# Sourced exclusively in smoke-x11's private Xvfb, D-Bus and home.
[[ $HOME == "$results/home" && $XDG_RUNTIME_DIR == "$results/run" && -n $DBUS_SESSION_BUS_ADDRESS ]]
export GSETTINGS_BACKEND=memory DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
export LC_ALL=C.UTF-8
export PATH="$PATH:/usr/libexec:/usr/lib/ibus"
unset IBUS_ADDRESS IBUS_ADDRESS_FILE IBUS_SESSION_ID FCITX_CONFIG_HOME FCITX_DATA_HOME
ime_cleanup() {
    for child in "$xim_pid" "$ime_pid"; do
        [[ -z $child ]] && continue
        kill "$child" 2>/dev/null || true
        wait "$child" 2>/dev/null || true
    done
}
ime_pid=
xim_pid=
trap ime_cleanup EXIT

case "$suite" in
    *ibus*)
        export XMODIFIERS=@im=ibus GTK_IM_MODULE=ibus
        export IBUS_ADDRESS_FILE="$XDG_RUNTIME_DIR/ibus.address"
        export IBUS_ADDRESS="unix:path=$XDG_RUNTIME_DIR/ibus.sock"
        command -v ibus-daemon ibus-x11 ibus-ui-gtk3 ibus-memconf ibus
        ibus-daemon --cache=none --address="$IBUS_ADDRESS" \
            --panel="$(command -v ibus-ui-gtk3)" --config="$(command -v ibus-memconf)" --emoji-extension=disable \
            >"$results/ime.log" 2>&1 &
        ime_pid=$!
        for _ in {1..60}; do
            [[ -S $XDG_RUNTIME_DIR/ibus.sock ]] && break
            sleep .1
        done
        ibus-x11 >>"$results/ime.log" 2>&1 &
        xim_pid=$!
        select_ibus() {
            # libpinyin can report an unsupported XKB layout after the engine
            # has already changed. Verify the active engine on the private bus.
            if [[ $(ibus engine 2>/dev/null) != "$1" ]]; then
                timeout 12 ibus engine "$1" || true
            fi
            sleep .45
            [[ $(ibus engine) == "$1" ]]
        }
        ime_on() { select_ibus libpinyin; }
        ime_off() { select_ibus xkb:us::eng; }
        ;;
    *fcitx*)
        export XMODIFIERS=@im=fcitx GTK_IM_MODULE=fcitx
        command -v fcitx5 fcitx5-remote
        mkdir -p "$XDG_CONFIG_HOME/fcitx5/conf"
        # Some releases default to an external preedit. Request inline text
        # explicitly in the composition suite and also test the stock profile.
        if [[ $suite != *-default ]]; then
            printf '%s\n' 'UseOnTheSpot=True' >"$XDG_CONFIG_HOME/fcitx5/conf/xim.conf"
        fi
        cat >"$XDG_CONFIG_HOME/fcitx5/profile" <<'PROFILE'
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=pinyin

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=pinyin
Layout=

[GroupOrder]
0=Default
PROFILE
        fcitx5 -D --disable cloudpinyin,ibusfrontend,wayland -u classicui >"$results/ime.log" 2>&1 &
        ime_pid=$!
        ime_on() { fcitx5-remote -s pinyin; sleep .45; }
        ime_off() { fcitx5-remote -s keyboard-us; sleep .3; }
        ;;
    *) echo "Unknown IME suite $suite" >&2; exit 2;;
esac
server="@server=${XMODIFIERS#@im=}"
for _ in {1..100}; do
    if xprop -root XIM_SERVERS | grep -Fq "$server"; then break; fi
    sleep .1
done
xprop -root XIM_SERVERS
if ! xprop -root XIM_SERVERS |grep -Fq "$server"; then
    cat "$results/ime.log" >&2
    exit 1
fi
# Let the panel finish selecting its initial layout before switching engines.
sleep .4
ime_off
