window_id '^NekoPix$' >/dev/null
sleep .95
shot 270,87,400,83
press ctrl+shift+x
wait_text quick "Edge Station"
grep -q 'Edge Station 2048' "$results/quick.txt"
tr -d ' ' <"$results/quick.txt" |grep -q 设备性能概览
shot 270,87,400,83
press shift+c .85
ocr=$(window_id '^文字识别 · NekoPix$')
picture(){ import -window "$ocr" "$results/$1.png"; }
# Wait for the actual copy button. Cold model startup varies by CPU.
for _ in {1..50};do
    picture compare
    if convert "$results/compare.png" -format '%[fx:p{879,575}.g>.34&&p{879,575}.r<.12]' info: |grep -qx 1;then break;fi
    sleep .23
done
press ctrl+s .3
wait_for_file txt
files=("$folder"/*.txt)
cmp "$results/quick.txt" "${files[0]}"
press ctrl+l .6
picture languages
press Escape
xdotool mousemove --window "$ocr" 24 335 mousedown 1 sleep .14 mousemove --window "$ocr" 378 336 sleep .2 mouseup 1 sleep .25
picture partial
press ctrl+c
xclip -o -selection clipboard -t UTF8_STRING >"$results/part.txt"
[[ $(cat "$results/part.txt") == "Edge Station 2048" ]]
press Escape
press ctrl+j
press ctrl+e
press ctrl+e
press ctrl+p
picture format
press ctrl+c
xclip -o -selection clipboard -t UTF8_STRING >"$results/formatted.txt"
[[ $(cat "$results/formatted.txt") == "EdgeStation2048设备性能概览" ]]
xdotool mousemove --window "$ocr" 920 124 sleep .12 click 1 sleep .5
press alt+Left .7
window_id '^截图 · NekoPix$' >/dev/null
snapshot returned
copy_png returned-image
[[ $(image_size "$results/returned-image.png") == 400x83 ]]
shot 270,87,400,83
press ctrl+shift+x
wait_text preferred "EdgeStation"
cmp "$results/preferred.txt" "$results/formatted.txt"
"$app" read "$results/returned-image.png" --merge --remove-space --zh-punctuation >"$results/cli.txt"
[[ $(cat "$results/cli.txt") == "$(cat "$results/preferred.txt")" ]]
"$app" read "$results/tall.png" --lang eng --json >"$results/tall.json"
python3 - "$results/tall.json" <<'CHECK'
import sys,json
d=json.load(open(sys.argv[1]))
# A row crosses both the first and second tile boundaries.
rows=d['text'].splitlines()
print("Long OCR",len(rows),rows[:1],rows[-1:])
assert len(rows)==7,rows
assert all("Sample" in s for s in rows),rows
for i,cy in enumerate([90,1510,3200,4490,5510,6400,7020]):
    matches=[w for w in d['words'] if w["line"]==i and w['text']=="Sample"]
    assert len(matches)==1,matches
    x,y,w,h=matches[0]["rect"]
    assert y<=cy<y+h,(cy,matches)
CHECK
echo 'OK  quick text, export, drag on original, back to frozen selection'
