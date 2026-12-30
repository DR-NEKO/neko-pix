window_id '^NekoPix$' >/dev/null
sleep .7
shot 265,92,924,528
copy_png before
"$app" read "$results/before.png" --sparse --json > "$results/words.json"
shot 265,92,924,528
press ctrl+shift+m 2.2
snapshot candidates
press space
snapshot reveal
press space
click 448 239
snapshot linked
press l
click 448 239
snapshot individual
drag 301 434 574 481
press Return
snapshot applied
copy_png redacted
[[ $(image_size "$results/redacted.png") == 924x528 ]]
assert_mask(){
    local pair="$1,$2"
    convert "$results/redacted.png" -format "%[fx:round(p{$pair}.r*255)==25&&round(p{$pair}.g*255)==33&&round(p{$pair}.b*255)==44&&p{$pair}.a==1]" info:|grep -qx "$3"
}
assert_mask 170 147 1
assert_mask 570 147 0
assert_mask 170 213 1
assert_mask 611 213 1
assert_mask 226 285 1
assert_mask 183 368 1
assert_mask 70 65 1
assert_mask 238 62 1
assert_mask 149 448 0
shot 265,92,924,528
press ctrl+shift+m 2.2
press Return
press ctrl+z
copy_png undo
compare -metric AE "$results/before.png" "$results/undo.png" null:
echo 'OK  local redaction review, synced and independent duplicates, manual extras, undo'
