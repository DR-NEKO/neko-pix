# Empty, visible Writer document. The only paste command is Ctrl+V via X11.
window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .6
shot 248,174,648,144
press a
drag 550 227 440 277
copy_png source
[[ $(image_size "$results/source.png") == 648x144 ]]
convert "$results/source.png" -format '%[fx:p{300,54}.r>.9&&p{300,54}.g<.5]' info: |grep -qx 1

start_writer(){
    export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS" GSETTINGS_BACKEND=memory
    export GIO_USE_VFS=local CUPS_SERVER="$results/no-print" SAL_DISABLE_OPENCL=1 SAL_DISABLEGL=1
    export TMPDIR="$results/tmp" PYTHONDONTWRITEBYTECODE=1
    mkdir -p "$TMPDIR"
    local args=()
    if [[ -n ${WRITER_SDK:-} ]];then
        # For the unpacked Ubuntu SDK only, reproduce its configured paths
        # in a process-local filesystem view. No system installation needed.
        local program=/usr/lib/libreoffice/program
        local usr="$WRITER_SDK/usr"
        cp -a "$WRITER_SDK/etc/libreoffice" "$results/etc-office"
        cp -a "$usr/lib/libreoffice/share/.registry/." "$results/etc-office/registry/"
        export SAL_USE_VCLPLUGIN=gen WRITER_PROGRAM="$program/soffice"
        export PYTHONPATH="$usr/lib/python3/dist-packages:$program"
        export URE_BOOTSTRAP="vnd.sun.star.pathname:$program/fundamentalrc"
        export LD_LIBRARY_PATH="$program:$usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH:$(dirname "$WRITER_PROOT")/../lib/x86_64-linux-gnu"
        args=("$WRITER_PROOT" -b "$usr/lib/libreoffice:/usr/lib/libreoffice"
            -b "$usr/share/libreoffice:/usr/share/libreoffice"
            -b "$usr/share/liblangtag:/usr/share/liblangtag"
            -b "$usr/share/libexttextcat:/usr/share/libexttextcat"
            -b "$results/etc-office:/etc/libreoffice")
    fi
    exec "${args[@]}" python3 -u tests/writer-paste.py
}
start_writer >"$results/writer.log" 2>&1 &
client=$!
writer_wait(){
    for _ in {1..200};do
        if [[ -e "$results/$1" ]];then return;fi
        kill -0 "$client" 2>/dev/null || break
        sleep .15
    done
    cat "$results/writer.log"
    touch "$results/writer-close"
    return 1
}
writer_wait writer-ready
writer=$(window_id 'LibreOffice Writer')
timeout 6 xdotool windowactivate --sync "$writer" sleep .75
snapshot blank
press ctrl+v .5
writer_wait writer-done
xdotool mousemove 40 41
snapshot writer
import -window "$writer" "$results/writer-window.png"
touch "$results/writer-close"
wait "$client"
cat "$results/writer.log"
[[ $(image_size "$results/writer-pasted.png") == 648x144 ]]
compare -metric AE "$results/source.png" "$results/writer-pasted.png" null: 2>"$results/ae"
echo "OK  ordinary Ctrl+V in Writer, embedded PNG pixel differences $(cat "$results/ae")"
