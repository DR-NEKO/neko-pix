source tests/gnome-tray-helpers.sh
window_id '^NekoPix$' >/dev/null
gnome-shell --version
sleep 1
tray disable
press Escape .5
"$app" show
window_id '^NekoPix$' >/dev/null
sleep .6
press Escape .5
"$app" bar show
window_id '^悬浮条 · NekoPix$' >/dev/null
sleep .6
"$app" bar hide
sleep .6
press ctrl+1 .6
window_id '^截图 · NekoPix$' >/dev/null
press Escape .5
echo 'OK  launcher, IPC and shortcut while the panel host is absent'
tray enable
tray layout 区域截图 贴图管理 "退出 NekoPix"
sleep .8
snapshot panel
tray_position NekoPix
convert "$results/panel.png" -crop "$geometry" +repage "$results/icon.png"
# Distinguish an actual painted icon from a registered, blank slot.
convert "$results/icon.png" -format '%[fx:standard_deviation>.02]' info: |grep -qx 1
tray_open 1
snapshot left
tray_position 区域截图 贴剪贴板内容 录屏选项 屏幕取色 更多截图 贴图管理 截图历史 贴图操作 实用工具 显示主面板 偏好设置 "退出 NekoPix"
press Escape .6
tray_open 3
snapshot right
tray_choose 实用工具
sleep .6
snapshot tools
tray_position 拼图 剪贴板文字转二维码 组合动作 找回录屏 "退出 NekoPix"
press Escape .6
tray_open 3
tray_choose 贴图管理
window_id '^贴图与历史 · NekoPix$' >/dev/null
press Escape .6
printf 'GNOME indicator' | xclip -i -selection clipboard
tray_open 2
window_id '^贴图 · NekoPix$' >/dev/null
snapshot pinned
press Escape .6
echo 'OK  real primary and secondary menus, library and middle-click pin'
xdotool mousemove 62 65
snapshot desktop
tray_open 3
tray_choose 区域截图
left=$((width-256))
select_area "$left" 72 "$((left+224))" 432
copy_png clean
[[ $(image_size "$results/clean.png") == 224x360 ]]
convert "$results/desktop.png" -crop 224x360+"$left"+72 +repage "$results/reference.png"
compare -metric AE "$results/clean.png" "$results/reference.png" null: 2>"$results/ae"
echo 'OK  no panel menu in capture'
tray_open 3
tray_choose 屏幕取色
window_id '^截图 · NekoPix$' >/dev/null
field=$(window_id '^Fieldnote')
xdotool sleep .6 mousemove --window "$field" 56 100 sleep .35 key Return
wait_text tray-color '#58DDBF'
echo 'OK  GNOME tray opens a clean color picker'
tray disable
sleep .5
tray enable
tray layout 区域截图 贴图管理 "退出 NekoPix"
sleep .8
tray_open 3
tray_choose 显示主面板
window_id '^NekoPix$' >/dev/null
echo 'OK  GNOME extension reload and activation'
