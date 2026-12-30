window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .5
field=$(window_id '^Fieldnote')
sample(){ xdotool mousemove --window "$field" 56 100 sleep .3; }
sample
press ctrl+1 .65
snapshot upgraded
press c .45
wait_text initial 'hsl(166, 66%, 61%)'
sample
press ctrl+1 .65
press Shift_L
press c .45
wait_text second 'hsv(166, 60%, 87%)'
"$app" pick-color
window_id '^截图 · NekoPix$' >/dev/null
sleep .65
sample
press c .45
wait_text standalone 'hsl(166, 66%, 61%)'
echo 'OK  0.9.11 upgrade, Shift to second slot, independent picker resets to first'
