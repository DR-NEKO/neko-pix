# Real mixed-language OCR on the same synthetic desktop as inline.sh. No Y,
# no OCR command, and no application-owned test hook for the first selection.
window_id '^NekoPix$' >/dev/null
field=$(window_id '^Fieldnote')
sleep .8
read -r left top < <(xwininfo -id "$field" | awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x,$4}')
printf 'clipboard untouched' | xclip -selection clipboard -i >"$results/clipboard.log" 2>&1
xdotool key ctrl+1
select_area "$((262+left))" "$((74+top))" "$((760+left))" "$((220+top))"
press 2 .25
pin=$(window_id '^贴图 · NekoPix$')
xdotool mousemove 28 91 windowactivate "$field" sleep .3
focus=$(xdotool getwindowfocus)
sleep "${AUTO_OCR_WAIT:-2.4}"
[[ $(xdotool getwindowfocus) = "$focus" ]]
[[ $(timeout 2 xclip -o -selection clipboard -t UTF8_STRING) = 'clipboard untouched' ]]
import -window "$pin" -crop "498x146+$pin_margin+$pin_margin" +repage "$results/quiet.png"
echo 'OK  Ctrl+1 to pin, no focus change and no clipboard writes during automatic OCR'

xdotool windowactivate "$pin" sleep .3
copy_png source
[[ $(image_size "$results/source.png") == 498x146 ]]
# Optional on minimal Xvfb hosts with no local cursor theme. Compare the
# actual cursor pixels served by X11 with the installed theme's I-beam.
if [[ ${AUTO_OCR_CURSOR:-0} = 1 ]]; then
    check_cursor() {
        python3 - "$1" <<'PY'
import ctypes as c, os, sys
P, U, S, I = c.c_void_p, c.c_ulong, c.c_ushort, c.c_uint
class Cursor(c.Structure):
    _fields_ = [('x', S), ('y', S), ('w', S), ('h', S), ('hx', S), ('hy', S),
                ('serial', U), ('pixels', c.POINTER(U))]
class Theme(c.Structure):
    _fields_ = [('version', I), ('size', I), ('w', I), ('h', I), ('hx', I),
                ('hy', I), ('delay', I), ('pixels', c.POINTER(I))]
X, F, C = (c.CDLL(lib) for lib in ('libX11.so.6', 'libXfixes.so.3', 'libXcursor.so.1'))
X.XOpenDisplay.restype = P
F.XFixesGetCursorImage.argtypes = [P]
F.XFixesGetCursorImage.restype = c.POINTER(Cursor)
C.XcursorLibraryLoadImage.argtypes = [c.c_char_p, c.c_char_p, c.c_int]
C.XcursorLibraryLoadImage.restype = c.POINTER(Theme)
expected = C.XcursorLibraryLoadImage(b'text', os.environ['XCURSOR_THEME'].encode(),
                                     int(os.environ['XCURSOR_SIZE'])).contents
current = F.XFixesGetCursorImage(X.XOpenDisplay(None)).contents
def shape(cursor):
    return (cursor.w, cursor.h, cursor.hx, cursor.hy,
            [p & 0xffffffff for p in cursor.pixels[:cursor.w * cursor.h]])
is_text = shape(current) == shape(expected)
assert is_text == (sys.argv[1] == 'text'), (sys.argv[1], shape(current)[:4], shape(expected)[:4])
PY
    }
    xdotool mousemove --window "$pin" "$((pin_margin+38))" "$((pin_margin+34))" sleep .3
    check_cursor text
    xdotool mousemove --window "$pin" "$((pin_margin+265))" "$((pin_margin+34))" sleep .3
    check_cursor text
    xdotool mousemove --window "$pin" "$((pin_margin+435))" "$((pin_margin+95))" sleep .3
    check_cursor blank
    echo 'OK  XFixes confirms themed I-beam over glyphs only'
fi
# Hover the old control strip and the text. Neither may change a pixel.
for spot in '446 18' '265 34' '405 95'; do
    read -r sx sy <<<"$spot"
    xdotool mousemove --window "$pin" "$((sx+pin_margin))" "$((sy+pin_margin))" sleep .6
    import -window "$pin" -crop "498x146+$pin_margin+$pin_margin" +repage "$results/hover-$sx.png"
    compare -metric AE "$results/source.png" "$results/hover-$sx.png" null: 2>"$results/hover-$sx.diff"
done
echo 'OK  no toolbar or status badge when hovering text, blank space or the former control strip'
xdotool mousemove --window "$pin" "$((pin_margin+265))" "$((pin_margin+34))" sleep .25 click 1 sleep .25
copy_png click_on_text
compare -metric AE "$results/source.png" "$results/click_on_text.png" null: 2>"$results/click.diff"
xdotool mousemove --window "$pin" "$((pin_margin+405))" "$((pin_margin+95))" click 1 sleep .35
echo 'OK  single click on a word keeps Ctrl+C on the image'
xdotool mousemove --window "$pin" "$((pin_margin+15))" "$((pin_margin+34))" mousedown 1 sleep .14 mousemove --window "$pin" "$((pin_margin+323))" "$((pin_margin+35))" sleep .16 mouseup 1 sleep .3
import -window "$pin" -crop "498x146+$pin_margin+$pin_margin" +repage "$results/selected.png"
press ctrl+c
wait_text english 'Edge Station 2048'
echo 'OK  direct drag selection copies text without entering a mode'

# Nothing below the selected line should change (no OCR action strip).
for image in selected source; do
    convert "$results/$image.png" -crop 498x75+0+71 +repage "$results/$image-bottom.png"
done
compare -metric AE "$results/source-bottom.png" "$results/selected-bottom.png" null: 2>"$results/bottom.diff"
xdotool mousemove --window "$pin" "$((pin_margin+38))" "$((pin_margin+34))" click 1 sleep .3
copy_png deselected
compare -metric AE "$results/source.png" "$results/deselected.png" null: 2>"$results/deselect.diff"
echo 'OK  no OCR toolbar, clicking on text clears selection and copies the image'
# A click on clear space clears selection. Drag from there and from the
# border and verify the *window* moves in both cases.
origin(){
    xwininfo -id "$pin" |awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x,$4}'
}
drag_pin(){
    read -r px py < <(origin)
    px=$((px+pin_margin)); py=$((py+pin_margin))
    drag "$((px+$1))" "$((py+$2))" "$((px+$1+57))" "$((py+$2+31))"
    read -r ax ay < <(origin)
    (( ax + pin_margin - px >= 45 && ay + pin_margin - py >= 20 ))
}
drag_pin 407 95
drag_pin 3 66
# Shift must also work when the whole image already fits. Start on the
# same glyph that triggered text selection earlier.
xdotool keydown Shift
drag_pin 38 34
xdotool keyup Shift
copy_png after_drag
compare -metric AE "$results/source.png" "$results/after_drag.png" null: 2>"$results/diff.txt"
echo 'OK  blank, border and Shift drags move the pin, Ctrl+C returns to image copy'

press r .55
xdotool mousemove --window "$pin" "$((pin_margin+69))" "$((pin_margin+24))" click --repeat 2 --delay 90 1 sleep .3
press ctrl+c
wait_text chinese '设备'
tr -d ' ' <"$results/chinese.txt" | grep -q '设备性能概览'
press Escape .6
if xwininfo -id "$pin" >/dev/null 2>&1; then echo 'Esc did not close passive pin'; exit 1; fi
echo 'OK  rotated Chinese line uses source coordinates and Esc closes directly'
