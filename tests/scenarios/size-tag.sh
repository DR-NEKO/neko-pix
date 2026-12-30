# Bottom-aligned crop. Click the size badge that used to be behind the toolbar.
window_id '^NekoPix$' >/dev/null
# Wait for the initial paint before dismissing the panel on slow renderers.
sleep .85
press Escape .45
shot 290,490,280,300
xdotool mousemove 821 356
snapshot bottom
# The area formerly behind the home panel must contain the desktop.
convert "$results/bottom.png" -format '%[fx:p{548,612}.r>.8]' info: |grep -qx 1
click 648 504
snapshot dimensions
click 619 419
snapshot square
press Escape
# Cancelling 1:1 must not constrain the subsequent resize.
drag 570 637 605 637
copy_png unlocked
[[ $(image_size "$results/unlocked.png") == 315x300 ]]
shot 290,490,280,300
click 648 504
click 619 419
press Return
copy_png locked
[[ $(image_size "$results/locked.png") == 280x280 ]]
echo 'OK  bottom size badge is reachable and a cancelled ratio never locks the selection'
