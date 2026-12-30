ime_type() { xdotool type --delay 85 "$1"; sleep .18; }
expect_field() {
    local name=$1 expected=$2
    printf "%s" waiting | xclip -selection clipboard -i >"$results/prepare.log" 2>&1
    press ctrl+a
    press ctrl+c
    timeout 4 xclip -o -selection clipboard -t UTF8_STRING >"$results/$name.txt"
    if ! cmp "$results/$name.txt" <(printf '%s' "$expected"); then
        snapshot "$name-failure"
        echo "Expected [$expected] got [$(cat "$results/$name.txt")]" >&2
        exit 1
    fi
    press End
}
window_id '^NekoPix$' >/dev/null
sleep 1
shot
copy_png bare
shot
press t
click 516 243
ime_on
ime_type nihao
click 403 353
ime_off
snapshot cancelled_click
copy_png dismissed
compare -metric AE "$results/bare.png" "$results/dismissed.png" null: 2>"$results/dismissed.txt"
shot
press t
click 516 243
ime_on
ime_type nihaoq
press BackSpace
snapshot preedit
xwininfo -root -tree > "$results/tree.txt"
python3 - "$results/tree.txt" <<'PY'
import re,sys
tree=open(sys.argv[1],encoding="utf-8").read()
windows = re.findall(r'"(?:Fcitx5 Input Window|ibus-ui-gtk3)"[^\n]*? (\d+)x(\d+)\+(\d+)\+(\d+)',tree)
assert any(int(w)>100 and 530<=int(x)<=680 and 275<=int(y)<=338 for w,h,x,y in windows),windows
PY
press space .5
snapshot committed
expect_field first '你好'
press shift+Return
ime_type zhongguo
snapshot second
press 1
expect_field multiline $'你好\n中国'
press ctrl+z
expect_field undone $'你好\n'
press ctrl+y
expect_field redone $'你好\n中国'
press BackSpace
expect_field erased $'你好\n中'
press ctrl+z
press ctrl+a
ime_type jietu
snapshot replace
press Escape
snapshot cancelled
printf '%s' waiting | xclip -selection clipboard -i >"$results/prepare.log" 2>&1
press ctrl+c
timeout 4 xclip -o -selection clipboard -t UTF8_STRING >"$results/restored.txt"
cmp "$results/restored.txt" <(printf '你好\n中国')
press End
ime_type shi
press ctrl+s
snapshot shortcut
press Escape
expect_field stillediting $'你好\n中国'
press ctrl+a
press ctrl+x
press ctrl+v
expect_field cutpaste $'你好\n中国'
press Return
snapshot written
press a
drag 546 158 398 248
copy_png output
# This point is on the test arrow. Pinyin remains enabled after text entry.
convert "$results/output.png" -format '%[fx:p{218,119}.r>.9&&p{218,119}.g<.5]' info: |grep -qx 1
ime_off
for y in 158 187; do
    convert "$results/output.png" -crop "70x27+262+$y" +repage -fx 'r>.85&&g<.55&&b<.55?1:0' -format '%[fx:mean>.015]' info: |grep -qx 1
done
echo "OK  annotation, actual two-line glyphs, candidates, correction, cancel, edit history and clipboard"
shot 270,87,260,74
press ctrl+s .5
ime_on
ime_type nihao
press space
expect_field filename '你好'
press ctrl+l .6
press ctrl+shift+n .45
ime_on
ime_type zhongguo
snapshot folder-preedit
press space
expect_field new-folder '中国'
press Return .6
press ctrl+Return .5
expect_field directory '~/Pictures/NekoPix/中国'
[[ ! -e "$folder/中国" ]]
ime_off
press ctrl+s .7
[[ $(image_size "$folder/中国/你好.png") == 260x74 ]]
echo "OK  IME input in two save dialog fields, verified output path and dimensions"
shot 270,87,400,83
press shift+c 1.7
ocr=$(window_id '^文字识别 · NekoPix$')
for _ in {1..65};do
    import -window "$ocr" "$results/ocr.png"
    if convert "$results/ocr.png" -format '%[fx:p{879,575}.g>.34&&p{879,575}.r<.12]' info: |grep -qx 1;then break;fi
    sleep .23
done
xdotool windowactivate "$ocr" sleep .3 mousemove --window "$ocr" 906 173 sleep .16 click 1 sleep .4
press ctrl+a
ime_on
ime_type nihao
snapshot ocr-preedit
press space
expect_field corrected '你好'
press Return
ime_off
press ctrl+s
wait_for_file txt
docs=("$folder"/*.txt)
head -n 1 "${docs[0]}" |grep -Fxq '你好'
echo "OK  corrected OCR text round-trip"
press Escape .5
"$app" show
home=$(window_id '^NekoPix$')
xdotool windowactivate "$home" sleep .6
press ctrl+w 1.0
settings=$(window_id '^偏好设置 · NekoPix$')
# Mutter may show "window ready" without transferring focus.
xdotool windowactivate "$settings" sleep .4 mousemove --window "$settings" 270 162 sleep .15 click 1 sleep .4
press Tab
press shift+Tab
import -window "$settings" "$results/settings.png"
press ctrl+a
ime_on
ime_type zhongguo
snapshot settings-preedit
press ctrl+s
sleep .3
file="$XDG_CONFIG_HOME/neko-pix/options.json"
press space
expect_field name '中国'
ime_off
press ctrl+s .75
python3 - "$file" <<'PY'
import sys,json
profile=json.load(open(sys.argv[1],encoding="utf-8"))['profiles'][0]
assert profile['name']=='中国',profile
PY
if grep -q 'XIMClientError' "$results/console.log"; then exit 1; fi
echo "OK  saved settings in temporary profile, no XIM protocol errors"
