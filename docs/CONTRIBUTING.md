# 参与 NekoPix

[项目首页](../README.md) · [使用指南](guide.md) · [提交问题](https://github.com/DR-NEKO/neko-pix/issues/new)

## 报告问题

请描述起始窗口、鼠标位置、按键顺序、预期结果和实际表现。比如拖动贴图后立即单击，和等一秒再单击，可能触发不同的事件。请附上桌面缩放比例、显示器数量和下列命令的输出。截图或录屏请先去掉个人信息。

```bash
neko-pix --version
echo "$XDG_SESSION_TYPE $XDG_CURRENT_DESKTOP"
dpkg --print-architecture
```

## 从源码构建

项目固定 Rust 1.101.0 和 Cargo.lock。Ubuntu 可用以下命令准备原生构建，需已有 rustup。板端原生构建与主机交叉构建见 [ARM64 构建说明](ARM64构建.md)。

```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libxkbcommon-x11-dev \
  libfontconfig-dev libfreetype-dev libxcb1-dev libx11-dev libssl-dev
rustup toolchain install 1.101.0 --profile minimal --component rustfmt
cargo test --locked
CARGO_PROFILE_RELEASE_OPT_LEVEL=1 cargo build --release --locked
scripts/package-deb.sh target/release/neko-pix dist
```

## 图形回归

`tests/run-x11.sh` 为每个场景创建独立的 X11 显示、临时用户目录、会话总线和剪贴板。基础场景使用 Xvfb 和 Openbox。测试识别前需安装 Tesseract 中英文语言包。

```bash
sudo apt install xvfb xauth openbox dbus-x11 xdotool xclip x11-utils imagemagick \
  python3 libcairo2 libpangocairo-1.0-0 tesseract-ocr-eng tesseract-ocr-chi-sim
tests/run-x11.sh target/release/neko-pix editor-fast pin-mouse pin-flow pin-smooth auto-ocr
```

用 `tests/run-x11.sh target/release/neko-pix pick-color gnome-pick-color` 验证主面板与截图取色、格式轮换、方向键微调、模板预览及复制后保留选区。GNOME 托盘入口还可用 `gnome-tray` 检查。

用 `tests/run-x11.sh target/release/neko-pix gnome-pin-reorder gnome-drag-tools gnome-order toolbar-actions` 验证简略菜单默认值、直接拖动、改名与自定义按钮。前三项需 GNOME Shell，也可去掉 `gnome-` 前缀在 Openbox 下运行。

在贴图上可用 `pin-compact`、`pin-compact-custom` 和 `gnome-pin-compact` 检查简略菜单的展开、键盘导航和命令执行。`gnome-pin-menu-long` 验证滚动列表与固定展开按钮，`gnomearm-compact` 使用 ARM64 安装环境测试切换和焦点。

窗口与长截图可用 `candidate-window` 和 `scroll-preview` 验证。GNOME 下可运行 `gnome-candidate-window`（需要 Python GI 和 GTK 3）、`gnome-candidate-files`（需要 Nautilus）、`gnome-scroll-preview` 和 `gnome-shadow`。

有 GNOME Shell X11 环境时，可以选择 `gnome-pin-flow`、`gnome-pin-switch`、`gnome-pin-smooth` 和 `gnome-auto-ocr`。输入法场景和额外依赖见[中文输入法验证](0.9-中文输入法.md)。修改上游依赖前请先查看 [GPUI 补丁说明](../vendor/gpui_platform_linux/NEKOPIX.md)。

## 提交改动

请说明要解决的用户问题、复现步骤和测试过的平台。界面变更请附修改前后的截图。修复交互问题时，尽量在 `tests/scenarios/` 下添加可重复的操作序列，并说明预期的窗口、像素或剪贴板结果。
