<div align="center">
  <img src="packaging/icons/neko-pix-256.png" width="96" height="96" alt="NekoPix">
  <h1>NekoPix</h1>
  <p>Linux 桌面截图、标注与贴图工具</p>
  <p>
    <a href="#安装">下载安装</a> ·
    <a href="docs/guide.md">使用指南</a> ·
    <a href="docs/cli.md">命令行</a> ·
    <a href="https://github.com/DR-NEKO/neko-pix/issues">反馈问题</a>
  </p>
</div>

按 <kbd>Ctrl</kbd> + <kbd>1</kbd>，指向窗口或拖出选区。按 <kbd>Ctrl</kbd> + <kbd>C</kbd> 复制，或单按 <kbd>2</kbd> 把截图贴在桌面上。

![在 GNOME 桌面框选图表，使用箭头标注数据并从图标工具栏选择操作](docs/screenshots/v96/capture.png)

- **截图与标注**　贴着窗口边缘拖动就能调整范围。拖动图标[自定义工具栏](docs/0.9.9-拖动排序.md)。用箭头和编号说明步骤，用马赛克或实色遮挡隐私。
- **[屏幕取色](docs/color-picker.md)**　按 <kbd>Ctrl+1</kbd> 查看鼠标旁的放大镜和色值，按 <kbd>C</kbd> 复制。轻按 <kbd>Shift</kbd> 在两种自选格式间切换，每次从当前组的第一项开始。框选后点工具栏吸管继续取色。
- **贴图与选字**　把参考图悬在其他窗口上方，滚轮缩放，中键还原。静态贴图默认在本机识别文字，拖选后复制文字，单击后复制整图。
- **长截图与录屏**　框选滚动区域，按 <kbd>L</kbd> 拼接长图，在选区旁查看实时预览，或按 <kbd>G</kbd> 录制操作。录制完成后可以裁剪、标注和导出。

## 安装

面向 Ubuntu GNOME **原生 X11** 桌面。运行 `echo "$XDG_SESSION_TYPE"` 应显示 `x11`，暂不支持 Wayland 和 XWayland。用 `dpkg --print-architecture` 查看系统架构。

| 架构 | 适用设备 | 下载 |
| --- | --- | --- |
| amd64 | Intel / AMD 电脑，glibc ≥ 2.35 | [下载 amd64.deb](https://github.com/DR-NEKO/neko-pix/releases/download/v0.9.12/neko-pix_0.9.12_amd64.deb) |
| arm64 | ARM64 主机及 Jetson Orin NX，glibc ≥ 2.39 | [下载 arm64.deb](https://github.com/DR-NEKO/neko-pix/releases/download/v0.9.12/neko-pix_0.9.12_arm64.deb) |

[预览版 v0.9.12](https://github.com/DR-NEKO/neko-pix/releases/tag/v0.9.12) · [SHA-256 校验清单](https://github.com/DR-NEKO/neko-pix/releases/download/v0.9.12/neko-pix-0.9.12.sha256) · [所有版本](https://github.com/DR-NEKO/neko-pix/releases)

在下载目录运行以下命令。升级前请保存需要保留的贴图，结束录制，并用 `neko-pix quit` 退出旧版后台进程。

```bash
sudo apt install "./neko-pix_0.9.12_$(dpkg --print-architecture).deb"
neko-pix
```

只想用快捷键时，可以用 `neko-pix background` 在后台启动。已有剪贴板内容时，按 <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>P</kbd> 直接贴出。

## 参与项目

NekoPix 使用 Rust 和 GPUI 构建。欢迎[提交问题](https://github.com/DR-NEKO/neko-pix/issues/new)、改进文档或发起 Pull Request。

[构建与测试](docs/CONTRIBUTING.md) · [ARM64 工具链](docs/ARM64构建.md) · [文档索引](docs/README.md)
