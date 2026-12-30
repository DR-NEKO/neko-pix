# Supply unpacked tesseract-ocr-jpn / -kor / -chi-tra via PACKS and Noto CJK to fontconfig.
: "${PACKS:?Point PACKS at a directory of traineddata files}"
window_id '^NekoPix$' >/dev/null
sleep 1
snapshot samples
"$app" models >"$results/before.txt"
for lang in jpn kor chi_tra;do
    case $lang in
        jpn) top=98; x=323; y=234; expected='日本語の文字認識';;
        kor) top=180; x=545; y=234; expected='한국어문자인식';;
        chi_tra) top=262; x=545; y=198; expected='繁體中文測試';;
    esac
    shot "257,$top,415,73"
    copy_png "$lang-source"
    shot "257,$top,415,73"
    press shift+c .9
    reader=$(window_id '^文字识别 · NekoPix$')
    press ctrl+l .62
    hit(){ xdotool mousemove --window "$reader" "$1" "$2" sleep .12 click 1 sleep .22; }
    hit "$x" "$y"
    hit 330 413
    printf '%s' "$PACKS/$lang.traineddata" | xclip -selection clipboard -i >"$results/clipboard.log" 2>&1
    press ctrl+v
    hit 691 413
    sleep .8
    import -window "$reader" "$results/$lang-installed.png"
    [[ -s "$XDG_DATA_HOME/neko-pix/tessdata/$lang.traineddata" ]]
    hit 665 492
    sleep .9
    import -window "$reader" "$results/$lang.png"
    press ctrl+c
    timeout 4 xclip -o -selection clipboard -t UTF8_STRING >"$results/$lang.txt"
    echo "$lang  $(cat "$results/$lang.txt")"
    tr -d ' ' <"$results/$lang.txt"|grep -Fq "$expected"
    press Escape
done
"$app" models >"$results/after.txt"
for lang in jpn kor chi_tra;do
    grep -q "$lang.*应用内已导入" "$results/after.txt"
    "$app" models remove "$lang"
    [[ ! -f "$XDG_DATA_HOME/neko-pix/tessdata/$lang.traineddata" ]]
    [[ -s "$PACKS/$lang.traineddata" ]]
done
grep -Eq '"ocr_lang"[ ]*:[ ]*"Mixed"' "$XDG_CONFIG_HOME/neko-pix/options.json"
shot "257,98,415,73"
press shift+c .8
window_id '^文字识别 · NekoPix$' >/dev/null
press Escape
echo 'OK  imported and recognized Japanese, Korean, traditional Chinese offline, removed app copies'
