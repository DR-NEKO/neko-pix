# NekoPix 命令行

[项目首页](../README.md) · [使用指南](guide.md)

同一用户和 X11 DISPLAY 使用同一后台进程。可在 GNOME 自定义快捷键中调用命令。托盘需要桌面提供 StatusNotifier 支持。退出时用面板「退出」或 `neko-pix quit`，录屏应先停止并等导出完成。

## 启动与退出

```bash
neko-pix
neko-pix background
neko-pix quit
neko-pix --help
```

## 截图

```bash
neko-pix capture --delay 3 --cursor --private
neko-pix cancel
neko-pix capture --rect 100,100,640,400
neko-pix capture --screen
neko-pix capture --last
```

## 屏幕取色

用 `neko-pix pick-color` 直接启动[取色器](color-picker.md)。可将此命令绑定到 GNOME 自定义快捷键。默认使用当前组的第一项，轻按 Shift 在两项间切换，滚轮或 Tab 浏览全部格式，左键复制到剪贴板，右键取消。

## 贴图与文件

```bash
neko-pix pin /path/to/image.png
neko-pix files /path/to/a /path/to/b
neko-pix open "图 A.png" "图 B.png"
```

## 识别与扫码

```bash
neko-pix qr
neko-pix read /path/to/document.png --json
neko-pix models
neko-pix scan /path/to/code.png
```

## 录屏

```bash
neko-pix record --rect 100,100,640,400 --edit --fps 24 --delay 3
neko-pix record --rect 100,100,640,400 --clicks --modifiers
neko-pix pause
neko-pix resume
neko-pix stop
neko-pix recover
```

## 拼图与公式

```bash
neko-pix collage a.png b.png
neko-pix formula '\frac{a+b}{2}' --out formula.png
```

## 悬浮条与组合动作

```bash
neko-pix bar show
neko-pix run --profile 1
neko-pix run --do copy,save,pin --last
neko-pix run --do save,collage --file a.png --file b.png
```

## 管理与设置

```bash
neko-pix desktop status
neko-pix pins
neko-pix history
neko-pix settings
```
